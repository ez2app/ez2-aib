//! ci.yml and aibd.yml: which run stops which, and which macOS cells run when (Andy 12-22: Python that
//! AIB 2.0 needs is rewritten in Rust; was `aib/tests/test-ci-concurrency-1ced7-1108.py` and
//! `aib/tests/test-ci-macos-capacity-1ced7-1108.py`). The conditions are worked out as GitHub does, not
//! compared as text:
//!
//! - a new push stops the old run of a pull request, never one of main (DECISION-8);
//! - main's macOS cells wait one behind the other by ref, and an old head's do not run (DECISION-17);
//! - `fresh-machine` on macOS only for main, `int/*`, `release/*` and `full-ci`; a draft runs no macOS cell
//!   (DECISION-24); the one run that the label `in-integ` starts is red there, not green;
//! - a machine is asked for only when the cell runs, and one that does not run says the right reason.
//!
//! `edited` is no trigger: a run that is skipped whole after an edit left a pull request blocked (#516).

#![allow(clippy::unwrap_used)] // a workflow that does not read as expected is a failed test

use serde_json::{json, Map, Value};
use std::path::Path;

fn workflow(name: &str) -> String {
    let at = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.github/workflows");
    let text = std::fs::read_to_string(at.join(name)).unwrap();
    text.replace('\r', "")
}

/// The lines under `key:` that stand further in, joined.
fn block(text: &str, indent: usize, key: &str) -> Option<String> {
    let head = format!("{}{key}:", " ".repeat(indent));
    let mut lines = text.lines().skip_while(|l| l.trim_end() != head);
    lines.next()?;
    let inside = |l: &&str| l.trim().is_empty() || l.len() - l.trim_start().len() > indent;
    let all: Vec<&str> = lines.take_while(inside).collect();
    Some(all.join("\n") + "\n")
}

fn job(name: &str) -> String {
    let ci = workflow("ci.yml");
    block(&block(&ci, 0, "jobs").unwrap(), 2, name).unwrap()
}

/// `key: value` that stands exactly this far in.
fn field(text: &str, indent: usize, key: &str) -> Option<String> {
    let head = format!("{}{key}: ", " ".repeat(indent));
    let v = text.lines().find_map(|l| l.strip_prefix(&head))?;
    Some(v.trim().to_owned())
}

fn concurrency(text: &str, indent: usize) -> (String, String) {
    let b = block(text, indent, "concurrency").expect("no concurrency");
    let of = |k| field(&b, indent + 2, k).unwrap();
    (of("group"), of("cancel-in-progress"))
}

// ── GitHub's expressions, the part these two files use ──

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Text(String),
    Num(f64),
    Op(&'static str),
    Name(String),
}

fn tokens(src: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut rest = src.trim_start();
    'next: while let Some(c) = rest.chars().next() {
        for op in ["&&", "||", "==", "!=", "!", "(", ")", ","] {
            if let Some(r) = rest.strip_prefix(op) {
                out.push(Tok::Op(op));
                rest = r.trim_start();
                continue 'next;
            }
        }
        if c == '\'' {
            let mut text = String::new();
            let mut it = rest[1..].char_indices().peekable();
            let end = loop {
                let (i, c) = it.next().expect("a text without an end");
                if c != '\'' {
                    text.push(c);
                } else if it.next_if(|(_, n)| *n == '\'').is_some() {
                    text.push('\'');
                } else {
                    break i + 2;
                }
            };
            out.push(Tok::Text(text));
            rest = rest[end..].trim_start();
            continue;
        }
        let word = |c: char| c.is_ascii_alphanumeric() || "_-.*".contains(c);
        let end = rest.find(|c| !word(c)).unwrap_or(rest.len());
        assert!(end > 0, "cannot read {rest:?}");
        let w = &rest[..end];
        out.push(match w.parse() {
            Ok(n) if c.is_ascii_digit() => Tok::Num(n),
            _ => Tok::Name(w.into()),
        });
        rest = rest[end..].trim_start();
    }
    out
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

fn text(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Number(n) if n.as_f64().is_some_and(|f| f.fract() == 0.0) => {
            format!("{}", n.as_f64().unwrap())
        }
        v => v.to_string(),
    }
}

/// Texts are the same whatever their case.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::String(a), Value::String(b)) => a.to_lowercase() == b.to_lowercase(),
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        _ => a == b,
    }
}

struct Expr<'a> {
    toks: Vec<Tok>,
    at: usize,
    ctx: &'a Value,
}

impl Expr<'_> {
    fn is(&mut self, op: &str) -> bool {
        let yes = matches!(self.toks.get(self.at), Some(Tok::Op(o)) if *o == op);
        self.at += usize::from(yes);
        yes
    }

    fn need(&mut self, op: &str) {
        assert!(self.is(op), "expected {op} at {:?}", &self.toks[self.at..]);
    }

    fn or(&mut self) -> Value {
        let mut v = self.and();
        while self.is("||") {
            let r = self.and();
            v = if truthy(&v) { v } else { r };
        }
        v
    }

    fn and(&mut self) -> Value {
        let mut v = self.compare();
        while self.is("&&") {
            let r = self.compare();
            v = if truthy(&v) { r } else { v };
        }
        v
    }

    fn compare(&mut self) -> Value {
        let mut v = self.not();
        loop {
            let want = if self.is("==") {
                true
            } else if self.is("!=") {
                false
            } else {
                return v;
            };
            let r = self.not();
            v = (same(&v, &r) == want).into();
        }
    }

    fn not(&mut self) -> Value {
        if self.is("!") {
            return (!truthy(&self.not())).into();
        }
        self.one()
    }

    fn one(&mut self) -> Value {
        if self.is("(") {
            let v = self.or();
            self.need(")");
            return v;
        }
        self.at += 1;
        let name = match self.toks[self.at - 1].clone() {
            Tok::Text(s) => return s.into(),
            Tok::Num(n) => return json!(n),
            Tok::Name(n) => n,
            t @ Tok::Op(_) => panic!("{t:?} here?"),
        };
        match name.as_str() {
            "true" => return true.into(),
            "false" => return false.into(),
            "null" => return Value::Null,
            _ => {}
        }
        if !self.is("(") {
            return self.look_up(&name);
        }
        let mut args = Vec::new();
        while !self.is(")") {
            args.push(self.or());
            self.is(",");
        }
        call(&name, &args)
    }

    fn look_up(&self, name: &str) -> Value {
        let mut now = vec![self.ctx.clone()];
        let mut star = false;
        for part in name.split('.') {
            if part == "*" {
                star = true;
                now = now
                    .into_iter()
                    .flat_map(|v| v.as_array().cloned().unwrap_or_default())
                    .collect();
            } else {
                now = now.into_iter().map(|v| v[part].clone()).collect();
            }
        }
        if star {
            now.retain(|v| !v.is_null());
            return now.into();
        }
        now.remove(0)
    }
}

fn call(name: &str, a: &[Value]) -> Value {
    let low = |v: &Value| text(v).to_lowercase();
    match (name, a) {
        ("contains", [Value::Array(all), one]) => all.iter().any(|v| same(v, one)).into(),
        ("contains", [hay, one]) => low(hay).contains(&low(one)).into(),
        ("startsWith", [hay, one]) => low(hay).starts_with(&low(one)).into(),
        ("format", [form, rest @ ..]) => {
            let put = |t: String, (n, v): (usize, &Value)| t.replace(&format!("{{{n}}}"), &text(v));
            rest.iter().enumerate().fold(text(form), put).into()
        }
        ("cancelled", []) => false.into(),
        _ => panic!("{name}{a:?}"),
    }
}

/// A field that is one `${{ }}` is its value; with text around it each is put in as text.
fn eval(src: &str, ctx: &Value) -> Value {
    let one = |s: &str| {
        let toks = tokens(s);
        let mut e = Expr { toks, at: 0, ctx };
        let v = e.or();
        assert_eq!(e.at, e.toks.len(), "more after the end: {s}");
        v
    };
    let src = src.trim();
    let Some((before, _)) = src.split_once("${{") else {
        return one(src);
    };
    let mut parts = src[before.len()..].split("${{").skip(1);
    if let (true, Some(p), None) = (before.is_empty(), parts.next(), parts.next()) {
        if let Some((e, "")) = p.split_once("}}") {
            return one(e);
        }
    }
    let mut out = before.to_owned();
    for p in src[before.len()..].split("${{").skip(1) {
        let (e, after) = p.split_once("}}").unwrap();
        out += &text(&one(e));
        out += after;
    }
    out.into()
}

#[test]
fn expressions_are_worked_out_as_github_does() {
    let c = json!({"a": {"b": "X"}, "l": [{"name": "full-ci"}]});
    for (src, want) in [
        ("a.b == 'x'", json!(true)),
        ("a.b != 'x'", json!(false)),
        ("false || 'y'", json!("y")),
        ("true && 'y' || 'z'", json!("y")),
        ("'' && 'y' || 'z'", json!("z")),
        ("!a.missing", json!(true)),
        ("!a.b == 'x'", json!(false)),
        ("contains(l.*.name, 'full-ci')", json!(true)),
        ("contains(l.*.name, 'full')", json!(false)),
        ("startsWith('int/x', 'int/')", json!(true)),
        ("format('pr-{0}', 7)", json!("pr-7")),
        ("'it''s'", json!("it's")),
        ("x-${{ a.b }}-${{ a.none }}", json!("x-X-")),
        ("${{ a.b }}", json!("X")),
    ] {
        assert_eq!(eval(src, &c), want, "{src}");
    }
}

// ── one situation ──

/// What GitHub knows then. `more`: `event` `action` `draft` `base` `head` `labels` `label` `stale` `os`
/// `python` `docs_only` `rust_only` `light`.
fn ctx(more: &Value) -> Value {
    let get = |k: &str, or: Value| more.get(k).cloned().unwrap_or(or);
    let event = get("event", json!("pull_request"));
    let pr = event == "pull_request";
    let light = [
        get("docs_only", json!("false")),
        get("rust_only", json!("false")),
    ]
    .contains(&json!("true"))
    .to_string();
    let labels = get("labels", json!([]));
    let labels: Vec<Value> = labels
        .as_array()
        .unwrap()
        .iter()
        .map(|n| json!({"name": n}))
        .collect();
    let only_pr = |v: Value, or: Value| if pr { v } else { or };
    let own = json!({"number": 7, "draft": get("draft", json!(false)), "labels": labels,
        "base": {"ref": get("base", json!("main"))}});
    json!({
        "github": {
            "event_name": event, "workflow": "ci", "run_id": 99, "sha": "abc", "ref": "refs/heads/main",
            "head_ref": only_pr(get("head", json!("feat/x")), json!("")),
            "base_ref": only_pr(get("base", json!("main")), json!("")),
            "event": {
                "action": get("action", json!("synchronize")),
                "pull_request": only_pr(own, Value::Null),
                "label": more.get("label").map(|n| json!({"name": n})),
            },
        },
        "matrix": {"os": get("os", json!("macos-latest")), "python": get("python", json!("3.12"))},
        "needs": {
            "tip": {"result": "success", "outputs": {"stale": get("stale", json!("false"))}},
            "docs": {"result": "success", "outputs": {
                "docs_only": get("docs_only", json!("false")),
                "rust_only": get("rust_only", json!("false")),
                "light": get("light", json!(light)),
            }},
        },
    })
}

/// `a` with what `b` says put over it.
fn with(a: &Value, b: &Value) -> Value {
    let mut all: Map<String, Value> = a.as_object().unwrap().clone();
    all.extend(b.as_object().unwrap().clone());
    all.into()
}

const PYTHONS: [&str; 3] = ["3.9", "3.12", "3.14"];
const JOBS: [&str; 2] = ["smoke", "fresh-machine"];

/// The machine that is asked for, and whether the cell runs.
fn cell(name: &str, more: &Value) -> (String, bool) {
    let (j, c) = (job(name), ctx(more));
    let run = eval(&field(&j, 6, "RUN_CELL").unwrap(), &c);
    (
        text(&eval(&field(&j, 4, "runs-on").unwrap(), &c)),
        truthy(&run),
    )
}

/// These `smoke` cells run on macOS then, and `fresh-machine` or not; a Mac is asked for only by them.
fn mac(smoke: &[&str], fresh: bool, more: &Value) {
    let machine = |run| if run { "macos-latest" } else { "ubuntu-latest" };
    for py in PYTHONS {
        let run = smoke.contains(&py);
        let got = cell("smoke", &with(more, &json!({"python": py})));
        assert_eq!(got, (machine(run).into(), run), "smoke {py} {more}");
    }
    let got = cell("fresh-machine", more);
    assert_eq!(got, (machine(fresh).into(), fresh), "fresh-machine {more}");
}

fn labelled() -> Value {
    json!({"action": "labeled", "label": "in-integ", "labels": ["in-integ"]})
}

#[test]
fn an_everyday_pull_request_runs_one_macos_cell() {
    for more in [
        json!({}),
        json!({"action": "ready_for_review"}),
        json!({"base": "feat/other"}), // on top of another: like any
        // the label that stays on changes nothing afterwards
        json!({"labels": ["in-integ"]}),
        json!({"labels": ["in-integ"], "action": "reopened"}),
        json!({"labels": ["in-integ"], "action": "ready_for_review"}),
    ] {
        mac(&["3.12"], false, &more);
    }
}

#[test]
fn a_draft_an_old_head_and_a_light_change_run_none() {
    mac(&[], false, &json!({"draft": true}));
    mac(&[], false, &json!({"draft": true, "base": "feat/other"}));
    mac(&[], false, &json!({"event": "push", "stale": "true"}));
    for light in [json!({"docs_only": "true"}), json!({"rust_only": "true"})] {
        for more in [
            json!({}),
            json!({"draft": true}),
            json!({"labels": ["full-ci"]}),
            json!({"event": "push"}),
            json!({"head": "int/x"}),
        ] {
            let more = with(&light, &more);
            mac(&[], false, &more);
            for python in PYTHONS {
                let own = with(&more, &json!({"os": "ubuntu-latest", "python": python}));
                assert_eq!(
                    cell("smoke", &own),
                    ("ubuntu-latest".into(), false),
                    "{own}"
                );
            }
        }
    }
    // the cells look at `light` alone
    mac(&[], false, &json!({"light": "true"}));
    mac(
        &["3.12"],
        false,
        &json!({"docs_only": "true", "light": "false"}),
    );
    mac(
        &["3.12"],
        false,
        &json!({"rust_only": "true", "light": "false"}),
    );
}

#[test]
fn main_integration_release_and_full_ci_run_all() {
    for more in [
        json!({"event": "push"}),
        json!({"head": "int/x"}),
        json!({"head": "release/v0.1.70"}),
        json!({"labels": ["full-ci"], "draft": true}),
        json!({"labels": ["full-ci"], "base": "other"}),
        json!({"labels": ["full-ci", "in-integ"], "action": "labeled", "label": "full-ci"}),
        with(&labelled(), &json!({"head": "int/x"})),
        with(&labelled(), &json!({"head": "release/v0.2.1"})),
        json!({"head": "int/x", "labels": ["in-integ"]}),
    ] {
        mac(&PYTHONS, true, &more);
    }
    for head in ["int/x", "release/v0.1.70"] {
        mac(&[], false, &json!({"head": head, "draft": true}));
    }
}

#[test]
fn only_the_run_that_in_integ_starts_leaves_macos_out() {
    for more in [
        json!({}),
        json!({"labels": ["full-ci", "in-integ"]}),
        json!({"draft": true}),
    ] {
        let more = with(&labelled(), &more);
        mac(&[], false, &more);
        ubuntu_runs(&more);
    }
}

fn ubuntu_runs(more: &Value) {
    for python in PYTHONS {
        let more = with(more, &json!({"os": "ubuntu-latest", "python": python}));
        // setup-python has no 3.9 on the newest one
        let machine = ["ubuntu-latest", "ubuntu-24.04"][usize::from(python == "3.9")];
        assert_eq!(cell("smoke", &more), (machine.into(), true), "{more}");
    }
    let more = with(more, &json!({"os": "ubuntu-latest"}));
    assert_eq!(cell("fresh-machine", &more), ("ubuntu-latest".into(), true));
}

#[test]
fn ubuntu_cells_always_run() {
    for more in [
        json!({}),
        json!({"draft": true}),
        json!({"base": "other"}),
        json!({"event": "push", "stale": "true"}),
    ] {
        ubuntu_runs(&more);
    }
}

// ── what a cell that does not run says ──

/// Name and condition of each step.
fn steps(j: &str) -> Vec<(String, Option<String>)> {
    let mut out: Vec<(String, Option<String>)> = Vec::new();
    for l in j.lines() {
        if let Some(s) = l.strip_prefix("      - ") {
            out.push((s.strip_prefix("name: ").unwrap_or("").into(), None));
        } else if let (Some(c), Some(last)) = (l.strip_prefix("        if: "), out.last_mut()) {
            last.1 = Some(c.into());
        }
    }
    out
}

/// The steps that say why this one did not run.
fn says(name: &str, more: &Value) -> Vec<String> {
    let (j, mut c) = (job(name), ctx(more));
    let env = |k: &str| truthy(&eval(&field(&j, 6, k).unwrap(), &c)).to_string();
    let env = json!({"RUN_CELL": env("RUN_CELL"), "YIELDED": env("YIELDED")});
    c["env"] = env;
    let about = |c: &str| {
        c.contains("RUN_CELL != 'true'")
            || c.contains("YIELDED == 'true'")
            || c == "needs.docs.outputs.light == 'true'"
    };
    let all = steps(&j).into_iter();
    all.filter(|(_, i)| i.as_ref().is_some_and(|i| about(i) && truthy(&eval(i, &c))))
        .map(|(n, _)| n)
        .collect()
}

const STALE: &str = "macOS cell skipped, main moved on (macos_unverified)";
const LIGHT: &str = "docs-only or Rust-only change, nothing else to run";
const YIELD: &str = "macOS cell yielded to the integration PR (not a verdict)";

#[test]
fn a_cell_that_does_not_run_says_the_right_reason() {
    let not_here = ["cell not run on this PR", "macOS cell not run on this PR"];
    for more in [json!({}), json!({"draft": true}), json!({"base": "other"})] {
        assert_eq!(says("fresh-machine", &more), [not_here[1]], "{more}");
        assert_eq!(
            says("smoke", &with(&more, &json!({"python": "3.9"}))),
            [not_here[0]]
        );
    }
    assert_eq!(says("smoke", &json!({"draft": true})), [not_here[0]]);
    let old = json!({"event": "push", "stale": "true"});
    for (j, python) in [
        ("fresh-machine", "3.12"),
        ("smoke", "3.12"),
        ("smoke", "3.9"),
    ] {
        assert_eq!(says(j, &with(&old, &json!({"python": python}))), [STALE]);
    }
    // a light change says only that, whatever else is so
    for light in [json!({"docs_only": "true"}), json!({"rust_only": "true"})] {
        for more in [
            json!({}),
            json!({"draft": true}),
            json!({"base": "other"}),
            old.clone(),
            labelled(),
        ] {
            for j in JOBS {
                for os in ["macos-latest", "ubuntu-latest"] {
                    for python in ["3.9", "3.12"] {
                        let own = json!({"os": os, "python": python});
                        let more = with(&with(&light, &more), &own);
                        assert_eq!(says(j, &more), [LIGHT], "{j} {more}");
                    }
                }
            }
        }
    }
    for (j, more) in [
        ("smoke", json!({})),
        ("fresh-machine", json!({"event": "push"})),
        (
            "fresh-machine",
            json!({"os": "ubuntu-latest", "draft": true}),
        ),
    ] {
        assert!(says(j, &more).is_empty(), "it runs: {j} {more}");
    }
}

#[test]
fn a_cell_that_yields_is_red_and_no_other_says_so() {
    for (j, python) in [
        ("fresh-machine", "3.12"),
        ("smoke", "3.12"),
        ("smoke", "3.9"),
    ] {
        let own = with(&labelled(), &json!({"python": python}));
        assert_eq!(says(j, &own), [YIELD]);
        assert!(says(j, &with(&own, &json!({"os": "ubuntu-latest"}))).is_empty());
        let stays = json!({"python": python, "labels": ["in-integ"]});
        assert!(!says(j, &stays).contains(&YIELD.to_owned()));
        let int = with(&own, &json!({"head": "int/x"}));
        assert!(!says(j, &int).contains(&YIELD.to_owned()));
    }
    for j in JOBS {
        let t = job(j);
        let (_, step) = t.split_once(&format!("- name: {YIELD}\n")).unwrap();
        let step = step.split("\n      - ").next().unwrap();
        assert!(step.contains("exit 1"), "{j}: {step}");
    }
}

// ── who wakes it, who stops whom ──

#[test]
fn a_new_push_stops_only_the_run_of_its_own_pull_request() {
    let all: Vec<_> = ["ci.yml", "aibd.yml"]
        .map(|n| concurrency(&workflow(n), 0))
        .into();
    assert_eq!(all[0], all[1], "one rule for both");
    let (group, cancel) = &all[0];
    let of = |more: Value| (eval(group, &ctx(&more)), eval(cancel, &ctx(&more)));
    assert_eq!(of(json!({})), (json!("ci-pr-7"), json!(true)));
    // each push to main its own: `github.ref` would be the same for all of them
    let push = json!({"event": "push"});
    assert_eq!(of(push.clone()), (json!("ci-abc"), json!(false)));
    assert!(!group.contains("github.ref") && !group.contains("github.head_ref"));
}

#[test]
fn macos_cells_of_main_wait_one_behind_the_other() {
    for j in JOBS {
        let (group, cancel) = concurrency(&job(j), 4);
        assert_eq!(cancel, "false", "{j}: one that runs is not stopped");
        let of = |more: Value| text(&eval(&group, &ctx(&more)));
        let push = |more: Value| of(with(&json!({"event": "push"}), &more));
        let main = push(json!({}));
        assert_eq!(main, format!("ci-{j}-refs/heads/main-macos-latest-3.12"));
        assert_ne!(
            main,
            push(json!({"python": "3.9"})),
            "each cell has its own"
        );
        // everything else is alone in its run; so is a head that is no longer the newest
        for more in [
            push(json!({"stale": "true"})),
            push(json!({"os": "ubuntu-latest"})),
            of(json!({})),
        ] {
            assert!(more.starts_with(&format!("ci-{j}-run-99-")), "{more}");
        }
        assert!(!group.contains("github.sha"));
    }
}

#[test]
fn what_starts_ci_and_what_the_cells_need() {
    let ci = workflow("ci.yml");
    let types = field(&ci, 4, "types").unwrap();
    let types: Vec<&str> = types
        .trim_matches(['[', ']'])
        .split(',')
        .map(str::trim)
        .collect();
    for t in [
        "opened",
        "synchronize",
        "reopened",
        "labeled",
        "ready_for_review",
    ] {
        assert!(types.contains(&t), "{t}");
    }
    assert!(!types.contains(&"edited"));
    assert!(!ci.contains("changes.base") && !ci.contains("edit-noop"));
    for j in JOBS {
        let t = job(j);
        assert_eq!(field(&t, 4, "needs").unwrap(), "[tip, docs]");
        assert_eq!(field(&t, 4, "if").unwrap(), "${{ !cancelled() }}");
        let red = "if: needs.tip.result != 'success' || needs.docs.result != 'success'";
        assert!(t.contains(red), "{j}: red when one of them is not there");
        assert!(t.contains("macos_unverified"), "{j}");
    }
    for j in ["tip", "docs"] {
        assert_eq!(field(&job(j), 4, "if"), None, "{j}");
    }
}

/// The very shell of the `tip` job, with a `gh` that says this head (none = it cannot be read).
#[cfg(unix)]
#[test]
fn only_an_older_push_to_main_is_stale() {
    use std::os::unix::fs::PermissionsExt as _;
    let t = job("tip");
    let (_, script) = t.split_once("        run: |\n").unwrap();
    let script: Vec<&str> = script
        .lines()
        .map(|l| l.strip_prefix("          ").unwrap_or(""))
        .collect();
    let run = |event: &str, sha: &str, head: &str| {
        let d = tempfile::tempdir().unwrap();
        let gh = d.path().join("gh");
        std::fs::write(
            &gh,
            "#!/bin/sh\n[ -n \"$FAKE_HEAD\" ] || exit 1\necho \"$FAKE_HEAD\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("{}:{}", d.path().display(), std::env::var("PATH").unwrap());
        let out = d.path().join("out");
        let o = std::process::Command::new("bash")
            .args(["-e", "-o", "pipefail", "-c", &script.join("\n")])
            .env("PATH", path)
            .env("GITHUB_EVENT_NAME", event)
            .env("GITHUB_SHA", sha)
            .env("GITHUB_REF_NAME", "main")
            .env("GITHUB_REPOSITORY", "o/r")
            .env("GITHUB_OUTPUT", &out)
            .env("FAKE_HEAD", head)
            .output()
            .unwrap();
        assert!(o.status.success());
        std::fs::read_to_string(out).unwrap()
    };
    assert_eq!(run("push", "a", "a"), "head=a\nstale=false\n");
    assert_eq!(run("push", "a", "b"), "head=b\nstale=true\n");
    assert_eq!(run("pull_request", "a", "b"), "stale=false\n");
    assert_eq!(
        run("push", "a", ""),
        "stale=false\n",
        "cannot be read: the newest"
    );
}
