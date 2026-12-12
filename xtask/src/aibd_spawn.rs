//! `aib-xtask aibd-spawn [--root DIR] [--base REF [--bootstrap]]`
//!
//! DECISION-guide-nonblocking-ebab8-1128 §七-3 (90856): a page request must not wait on a child
//! program (11-28 GET /api/v1/guide p50 9.1 s = codesign per program, every call). Every file
//! under `crates/aibd/src` that builds a `Command::new` outside test code needs a row in
//! [`LIST`]: `path<TAB>category<TAB>n<TAB>reason`, n = how many it builds (a file listed as `act`
//! cannot add a GET-path spawn unseen: the count changes, 3e53b L1). Categories:
//!   get    on a GET path today (known debt: the row names the route; it may only go away)
//!   act    only from a POST action  ·  bg  only from a timer / thread (the request reads a cache)
//!   boot   CLI, ctl client, install  ·  unsure  not traced to the end yet
//! A new spawning file without a row, or a row for a file that no longer spawns, is refused, so
//! the list follows the code. With `--base REF` a `get` row that REF's list did not have as
//! `get` is refused too: a pull request cannot add a new GET-path spawn by listing it. A base
//! without the list counts as an empty list unless `--bootstrap` (the pull request adding it).
//! Only `Command::new` is counted: `thread::Builder::spawn` / `tokio::spawn` start no program,
//! and every program start builds a `Command` first. A name that hides it (`use … Command as C`,
//! `type C = Command`, `<Command>::new`) is refused outright, wherever it is (3e53b L2).
//!
//! exit: 0 the list matches, 1 refused, 2 cannot tell (unreadable file, bad line, git failed).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use proc_macro2::{TokenStream, TokenTree};
use syn::visit::Visit;

/// The list, relative to the repository root.
pub const LIST: &str = "docs/policy/aibd-spawn-allow.tsv";
/// The folder that is scanned, relative to the repository root.
pub const SRC: &str = "crates/aibd/src";

pub const CATEGORIES: &[&str] = &["get", "act", "bg", "boot", "unsure"];

const USAGE: &str =
    "usage: aib-xtask aibd-spawn [--root DIR] (--base REF [--bootstrap] | --counts)";

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Row {
    pub path: String,
    pub category: String,
    pub n: usize,
}

/// `path<TAB>category<TAB>n<TAB>reason`; `#` comments and blank lines ignored, anything else is an
/// error (a typo must not pass a spawn).
pub fn parse_list(text: &str) -> Result<Vec<Row>, String> {
    let mut out: Vec<Row> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let t = line.trim_end_matches('\r');
        if t.trim().is_empty() || t.trim_start().starts_with('#') {
            continue;
        }
        let f: Vec<&str> = t.split('\t').collect();
        match f.as_slice() {
            [path, cat, n, why]
                if !path.is_empty()
                    && CATEGORIES.contains(cat)
                    && n.parse::<usize>().is_ok_and(|n| n > 0)
                    && !why.trim().is_empty() =>
            {
                if out.iter().any(|r| r.path == *path) {
                    return Err(format!("{LIST}:{}: {path} is listed twice", i + 1));
                }
                out.push(Row {
                    path: (*path).to_string(),
                    category: (*cat).to_string(),
                    n: n.parse().unwrap_or(0),
                });
            }
            _ => {
                return Err(format!(
                    "{LIST}:{}: want path<TAB>{}<TAB>n<TAB>reason, got {t:?}",
                    i + 1,
                    CATEGORIES.join("|")
                ))
            }
        }
    }
    Ok(out)
}

/// `#[test]`, `#[cfg(test)]` or `#[cfg(all(test, ...))]`: code that only exists in tests.
fn is_cfg_test(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("test")
            || (a.path().is_ident("cfg")
                && a.parse_args::<syn::Meta>().is_ok_and(|m| test_only(&m)))
    })
}

fn test_only(m: &syn::Meta) -> bool {
    match m {
        syn::Meta::Path(p) => p.is_ident("test"),
        syn::Meta::List(l) if l.path.is_ident("all") => l
            .parse_args_with(
                syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated,
            )
            .is_ok_and(|xs| xs.iter().any(test_only)),
        _ => false,
    }
}

/// `Command as …` or `< Command > ::` anywhere in a token stream (macro bodies): a name that hides
/// a `Command::new` from the count (3e53b L2).
fn tokens_hide(ts: TokenStream) -> usize {
    let toks: Vec<TokenTree> = ts.into_iter().collect();
    let mut n = 0;
    for (i, t) in toks.iter().enumerate() {
        match t {
            TokenTree::Ident(id) if id == "Command" => {
                let after_as = matches!(toks.get(i + 1), Some(TokenTree::Ident(x)) if x == "as");
                let punct = |k: usize, c: char| matches!(toks.get(k), Some(TokenTree::Punct(p)) if p.as_char() == c);
                // `<Command>::` only: `Option<Command>` in a macro body is a type, not a call
                // (f163c r2 N3)
                // walk back over a path (`std :: process ::`, a leading `::` too) to its `<`
                let mut k = i;
                while k >= 3
                    && punct(k - 1, ':')
                    && punct(k - 2, ':')
                    && matches!(toks.get(k - 3), Some(TokenTree::Ident(_)))
                {
                    k -= 3;
                }
                if k >= 2 && punct(k - 1, ':') && punct(k - 2, ':') {
                    k -= 2;
                }
                let in_angle = k > 0 && punct(k - 1, '<') && punct(i + 1, '>') && punct(i + 2, ':');
                if after_as || in_angle {
                    n += 1;
                }
            }
            TokenTree::Group(g) => n += tokens_hide(g.stream()),
            _ => {}
        }
    }
    n
}

/// `Command :: new` anywhere in a token stream (macro bodies).
fn tokens_spawn(ts: TokenStream) -> usize {
    let toks: Vec<TokenTree> = ts.into_iter().collect();
    let mut n = 0;
    for (i, t) in toks.iter().enumerate() {
        match t {
            TokenTree::Ident(id) if id == "Command" => {
                let colon = |k: usize| matches!(toks.get(k), Some(TokenTree::Punct(p)) if p.as_char() == ':');
                if colon(i + 1)
                    && colon(i + 2)
                    && matches!(toks.get(i + 3), Some(TokenTree::Ident(x)) if x == "new")
                {
                    n += 1;
                }
            }
            TokenTree::Group(g) => n += tokens_spawn(g.stream()),
            _ => {}
        }
    }
    n
}

/// What one file builds outside test code.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct Scan {
    /// `Command::new` calls.
    pub n: usize,
    /// Names that hide one (`use … as`, `type` alias, `<Command>::new`): refused.
    pub hidden: Vec<String>,
}

fn ends_command(t: &syn::Type) -> bool {
    matches!(t, syn::Type::Path(p) if p.path.segments.last().is_some_and(|s| s.ident == "Command"))
}

#[derive(Default)]
struct Count(Scan);

impl<'a> Visit<'a> for Count {
    fn visit_item_use(&mut self, u: &'a syn::ItemUse) {
        if !is_cfg_test(&u.attrs) {
            syn::visit::visit_item_use(self, u);
        }
    }
    fn visit_item_mod(&mut self, m: &'a syn::ItemMod) {
        if !is_cfg_test(&m.attrs) {
            syn::visit::visit_item_mod(self, m);
        }
    }
    fn visit_item_fn(&mut self, f: &'a syn::ItemFn) {
        if !is_cfg_test(&f.attrs) {
            syn::visit::visit_item_fn(self, f);
        }
    }
    fn visit_impl_item_fn(&mut self, f: &'a syn::ImplItemFn) {
        if !is_cfg_test(&f.attrs) {
            syn::visit::visit_impl_item_fn(self, f);
        }
    }
    fn visit_item_impl(&mut self, i: &'a syn::ItemImpl) {
        if !is_cfg_test(&i.attrs) {
            syn::visit::visit_item_impl(self, i);
        }
    }
    fn visit_stmt(&mut self, s: &'a syn::Stmt) {
        if let syn::Stmt::Local(l) = s {
            if is_cfg_test(&l.attrs) {
                return;
            }
        }
        syn::visit::visit_stmt(self, s);
    }
    fn visit_use_rename(&mut self, r: &'a syn::UseRename) {
        if r.ident == "Command" {
            self.0.hidden.push(format!("use Command as {}", r.rename));
        }
        syn::visit::visit_use_rename(self, r);
    }
    fn visit_item_type(&mut self, t: &'a syn::ItemType) {
        if !is_cfg_test(&t.attrs) {
            if ends_command(&t.ty) {
                self.0.hidden.push(format!("type {} = Command", t.ident));
            }
            syn::visit::visit_item_type(self, t);
        }
    }
    fn visit_expr_path(&mut self, p: &'a syn::ExprPath) {
        if let Some(q) = &p.qself {
            if ends_command(&q.ty) {
                self.0.hidden.push("<Command>::…".to_string());
            }
        }
        let s: Vec<String> = p
            .path
            .segments
            .iter()
            .map(|x| x.ident.to_string())
            .collect();
        if s.len() >= 2 && s[s.len() - 2] == "Command" && s[s.len() - 1] == "new" {
            self.0.n += 1;
        }
        syn::visit::visit_expr_path(self, p);
    }
    fn visit_macro(&mut self, m: &'a syn::Macro) {
        self.0.n += tokens_spawn(m.tokens.clone());
        for _ in 0..tokens_hide(m.tokens.clone()) {
            self.0
                .hidden
                .push(format!("Command renamed inside {}!", path_name(&m.path)));
        }
    }
}

fn path_name(p: &syn::Path) -> String {
    p.segments
        .iter()
        .map(|s| s.ident.to_string())
        .collect::<Vec<_>>()
        .join("::")
}

/// What the file builds outside `#[cfg(test)]` / `#[test]` code.
pub fn count_spawns(src: &str) -> Result<Scan, String> {
    let f = syn::parse_file(src).map_err(|e| e.to_string())?;
    if is_cfg_test(&f.attrs) {
        return Ok(Scan::default());
    }
    let mut c = Count::default();
    c.visit_file(&f);
    Ok(c.0)
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let p = e?.path();
        if p.is_dir() {
            rs_files(&p, out)?;
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
    Ok(())
}

/// What the check says about one tree: (refusals, notes).
pub fn judge(
    spawning: &BTreeMap<String, usize>,
    list: &[Row],
    base: Option<&[Row]>,
) -> Vec<String> {
    let mut bad = Vec::new();
    for (path, n) in spawning {
        if !list.iter().any(|r| &r.path == path) {
            bad.push(format!(
                "{path}: {n} Command::new outside tests and no row in {LIST}; add path<TAB>category<TAB>reason (a GET path must not wait on a program: move it to a timer / cache)"
            ));
        }
    }
    for r in list {
        match spawning.get(&r.path) {
            None => bad.push(format!(
                "{}: listed in {LIST} but builds no Command::new any more; remove the row",
                r.path
            )),
            Some(n) if *n != r.n => bad.push(format!(
                "{}: builds {n} Command::new, the row says {}; a new one needs its own look (category) before the count is changed",
                r.path, r.n
            )),
            Some(_) => {}
        }
        if let Some(b) = base {
            let was_get = b.iter().any(|x| x.path == r.path && x.category == "get");
            if r.category == "get" && !was_get {
                bad.push(format!(
                    "{}: new `get` row (a spawn on a GET path); the base list did not have it as get",
                    r.path
                ));
            }
        }
    }
    bad
}

fn git_out(root: &Path, args: &[&str]) -> Result<String, String> {
    let o = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !o.status.success() {
        return Err(format!(
            "git {}: rc {:?} {}",
            args.join(" "),
            o.status.code(),
            String::from_utf8_lossy(&o.stderr).trim()
        ));
    }
    String::from_utf8(o.stdout).map_err(|e| e.to_string())
}

/// The list at `rev`: none when `rev` is a commit without the file. Any other git failure (a
/// mistyped ref, a shallow clone without it) is an error, never "no list": that would let every
/// get row through (3e53b L4, f163c L1).
pub fn base_list_at(root: &Path, rev: &str) -> Result<Option<Vec<Row>>, String> {
    git_out(
        root,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{rev}^{{commit}}"),
        ],
    )
    .map_err(|e| format!("{rev} is not a commit here: {e}"))?;
    let have = git_out(root, &["ls-tree", "--name-only", rev, "--", LIST])?;
    if have.trim().is_empty() {
        return Ok(None);
    }
    let text = git_out(root, &["show", &format!("{rev}:{LIST}")])?;
    parse_list(&text).map(Some)
}

/// Every file under [`SRC`] of `root` that builds a program, with how many, and the names that hide
/// one.
fn scan_tree(root: &Path) -> Result<(BTreeMap<String, usize>, Vec<String>), String> {
    let mut files = Vec::new();
    rs_files(&root.join(SRC), &mut files).map_err(|e| format!("{SRC}: {e}"))?;
    files.sort();
    let mut spawning = BTreeMap::new();
    let mut hidden = Vec::new();
    for f in &files {
        let rel = f.strip_prefix(root).unwrap_or(f).to_string_lossy();
        let rel = rel.replace('\\', "/");
        let text = std::fs::read_to_string(f).map_err(|e| format!("{rel}: {e}"))?;
        let scan = count_spawns(&text).map_err(|e| format!("{rel}: {e}"))?;
        for h in &scan.hidden {
            hidden.push(format!(
                "{rel}: {h} hides a Command::new from this count; write Command::new"
            ));
        }
        if scan.n > 0 {
            spawning.insert(rel, scan.n);
        }
    }
    Ok((spawning, hidden))
}

pub fn run(root: &Path, args: &[String]) -> u8 {
    let mut root = root.to_path_buf();
    let mut base: Option<String> = None;
    let mut bootstrap = false;
    let mut counts = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let next = it.as_slice().first().cloned();
        match (a.as_str(), next) {
            ("--root", Some(v)) => {
                root = PathBuf::from(v);
                it.next();
            }
            ("--base", Some(v)) => {
                base = Some(v);
                it.next();
            }
            ("--bootstrap", _) => bootstrap = true,
            ("--counts", _) => counts = true,
            _ => {
                eprintln!("{USAGE}");
                return 2;
            }
        }
    }
    // without a base the get rule is not checked at all: refuse instead of passing quietly
    // (3e53b r2 N2; locally `--base HEAD`, CI the pull request's base)
    if base.is_none() && !counts {
        eprintln!("aibd-spawn: --base REF is required (locally --base HEAD); {USAGE}");
        return 2;
    }
    let list = match std::fs::read_to_string(root.join(LIST))
        .map_err(|e| format!("{LIST}: {e}"))
        .and_then(|t| parse_list(&t))
    {
        Ok(l) => l,
        Err(e) => {
            eprintln!("aibd-spawn: {e}");
            return 2;
        }
    };
    let base_list = match base.as_deref() {
        None => None,
        Some(b) => match base_list_at(&root, b) {
            Err(e) => {
                eprintln!("aibd-spawn: base {e}");
                return 2;
            }
            Ok(Some(l)) => Some(l),
            // the base has no list (the pull request that adds it): only --bootstrap takes this
            // list as the start; without it the base list is empty and every get row is new
            Ok(None) if bootstrap => {
                println!(
                    "aibd-spawn: base {b} has no {LIST}; --bootstrap: this list is the start ({} get rows taken as they are)",
                    list.iter().filter(|r| r.category == "get").count()
                );
                Some(list.clone())
            }
            Ok(None) => {
                println!(
                    "aibd-spawn: base {b} has no {LIST}: the base list is empty, every get row is new (--bootstrap takes this list as the start)"
                );
                Some(Vec::new())
            }
        },
    };
    let (spawning, hidden) = match scan_tree(&root) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("aibd-spawn: {e}");
            return 2;
        }
    };
    if counts {
        // the true count per file, to fill or check the list (no judgement)
        for (path, n) in &spawning {
            println!("COUNT {path}\t{n}");
        }
        for h in &hidden {
            println!("HIDDEN {h}");
        }
        return 0;
    }
    let mut bad = hidden;
    bad.extend(judge(&spawning, &list, base_list.as_deref()));
    let gets = list.iter().filter(|r| r.category == "get").count();
    for b in &bad {
        println!("REFUSED {b}");
    }
    println!(
        "aibd-spawn: {} files build Command::new, {} rows ({gets} get), {} refused",
        spawning.len(),
        list.len(),
        bad.len()
    );
    u8::from(!bad.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_code_does_not_count_and_a_macro_body_does() {
        let src = r#"
            fn a() { let _ = std::process::Command::new("x"); }
            fn b() { let _ = Command::new("y").spawn(); std::thread::Builder::new().spawn(|| {}); }
            fn c() { m!(Command::new("z")); }
            #[cfg(test)]
            mod tests { fn t() { Command::new("t"); } }
            #[cfg(all(test, unix))]
            mod t3 { fn t() { Command::new("t"); } }
            #[cfg(any(test, unix))]
            fn d() { Command::new("d"); }
            #[test]
            fn t2() { Command::new("t"); }
        "#;
        assert_eq!(count_spawns(src).unwrap().n, 4);
        assert_eq!(
            count_spawns("#![cfg(test)]\nfn a() { Command::new(\"x\"); }")
                .unwrap()
                .n,
            0
        );
        assert_eq!(
            count_spawns("fn a() { tokio::spawn(async {}); }")
                .unwrap()
                .n,
            0
        );
    }

    #[test]
    fn a_base_without_the_list_is_none_and_a_bad_ref_is_an_error() {
        let d = std::env::temp_dir().join(format!("aibd-spawn-base-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("docs/policy")).unwrap();
        let git = |a: &[&str]| {
            let ok = Command::new("git")
                .arg("-C")
                .arg(&d)
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(a)
                .output()
                .unwrap()
                .status
                .success();
            assert!(ok, "git {a:?}");
        };
        git(&["init", "-q"]);
        std::fs::write(d.join("a.txt"), "a").unwrap();
        git(&["add", "a.txt"]);
        git(&["commit", "-qm", "no list"]);
        assert_eq!(base_list_at(&d, "HEAD").unwrap(), None);
        std::fs::write(d.join(LIST), "a.rs\tget\t1\tGET /a\n").unwrap();
        git(&["add", LIST]);
        git(&["commit", "-qm", "list"]);
        let l = base_list_at(&d, "HEAD").unwrap().unwrap();
        assert_eq!(l, vec![row("a.rs", "get", 1)]);
        assert_eq!(base_list_at(&d, "HEAD~1").unwrap(), None);
        assert!(base_list_at(&d, "no-such-ref").is_err());
        // a tree is not a commit (ls-tree alone would read it)
        assert!(base_list_at(&d, "HEAD^{tree}").is_err());
        assert!(base_list_at(&d, "0000000000000000000000000000000000000000").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_name_that_hides_command_is_refused() {
        let hid = |s: &str| count_spawns(s).unwrap().hidden.len();
        assert_eq!(
            hid("use std::process::Command as C;\nfn a() { C::new(\"x\"); }"),
            1
        );
        assert_eq!(hid("use std::process::{Command as C, Stdio};"), 1);
        assert_eq!(hid("type C = std::process::Command;"), 1);
        assert_eq!(hid("fn a() { <Command>::new(\"x\"); }"), 1);
        assert_eq!(hid("fn a() { <std::process::Command>::new(\"x\"); }"), 1);
        assert_eq!(hid("fn a() { m!(<Command>::new(\"x\")); }"), 1);
        assert_eq!(hid("fn a() { m!(Option<Command>, Vec<Command>); }"), 0);
        // a path inside the angle brackets (3e53b r3 N1: the token before Command is `:`)
        assert_eq!(
            hid("fn a() { m!(<std::process::Command>::new(\"x\")); }"),
            1
        );
        assert_eq!(
            hid("fn a() { m!(<::std::process::Command>::new(\"x\")); }"),
            1
        );
        assert_eq!(hid("fn a() { m!(Option<std::process::Command>); }"), 0);
        assert_eq!(
            hid("macro_rules! m { () => { use std::process::Command as C; } }"),
            1
        );
        assert_eq!(
            hid("use std::process::Command;\nfn a() { Command::new(\"x\"); }"),
            0
        );
        assert_eq!(
            hid("#[cfg(test)]\nmod t { use std::process::Command as C; }"),
            0
        );
        assert_eq!(hid("#[cfg(test)]\nuse std::process::Command as C;"), 0);
    }

    #[test]
    fn the_list_has_four_fields_a_known_category_a_count_and_no_twice() {
        let ok = parse_list("# c\n\na.rs\tget\t2\tGET /x\nb.rs\tboot\t1\tcli\n").unwrap();
        assert_eq!(ok.len(), 2);
        assert_eq!(ok[0].category, "get");
        assert_eq!(ok[0].n, 2);
        assert!(parse_list("a.rs\tget\tx\n").is_err());
        assert!(parse_list("a.rs\tget\t1\n").is_err());
        assert!(parse_list("a.rs\tfast\t1\twhy\n").is_err());
        assert!(parse_list("a.rs\tget\t1\t \n").is_err());
        assert!(parse_list("a.rs\tget\t0\twhy\n").is_err());
        assert!(parse_list("a.rs\tget\ttwo\twhy\n").is_err());
        assert!(parse_list("a.rs\tget\t1\tx\na.rs\tact\t1\ty\n").is_err());
    }

    fn row(p: &str, c: &str, n: usize) -> Row {
        Row {
            path: p.into(),
            category: c.into(),
            n,
        }
    }

    #[test]
    fn an_unlisted_spawn_a_stale_row_and_a_new_get_row_are_refused() {
        let spawning: BTreeMap<String, usize> =
            [("a.rs".to_string(), 1), ("b.rs".to_string(), 2)].into();
        let list = vec![row("a.rs", "act", 1), row("b.rs", "get", 2)];
        assert!(judge(&spawning, &list, None).is_empty());
        // a.rs (act) builds one more: refused until the row is looked at again
        let mut one_more = spawning.clone();
        one_more.insert("a.rs".into(), 2);
        let bad = judge(&one_more, &list, None);
        assert_eq!(bad.len(), 1);
        assert!(bad[0].starts_with("a.rs: builds 2"), "{bad:?}");
        // a new spawning file
        let mut more = spawning.clone();
        more.insert("c.rs".into(), 1);
        let bad = judge(&more, &list, None);
        assert_eq!(bad.len(), 1);
        assert!(bad[0].starts_with("c.rs:"), "{bad:?}");
        // a row whose file stopped spawning
        let fewer: BTreeMap<String, usize> = [("a.rs".to_string(), 1)].into();
        let bad = judge(&fewer, &list, None);
        assert_eq!(bad.len(), 1);
        assert!(bad[0].starts_with("b.rs:"), "{bad:?}");
        // b.rs was get in the base: kept; a.rs turned get: refused
        let base = vec![row("a.rs", "act", 1), row("b.rs", "get", 2)];
        assert!(judge(&spawning, &list, Some(&base)).is_empty());
        let now = vec![row("a.rs", "get", 1), row("b.rs", "get", 2)];
        let bad = judge(&spawning, &now, Some(&base));
        assert_eq!(bad.len(), 1);
        assert!(bad[0].starts_with("a.rs:"), "{bad:?}");
    }

    /// 5b560 12-13: the list of this very tree, checked by the ordinary tests, so a file that
    /// starts a program and is not listed is red in CI with no step of its own (13 were not, 12-13).
    /// Whether a `get` row is new is not said here: that needs a base (`--base`).
    #[test]
    fn the_list_is_of_this_tree() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let list = std::fs::read_to_string(root.join(LIST)).unwrap();
        let (spawning, hidden) = scan_tree(root).unwrap();
        assert!(spawning.len() > 20, "reason: nothing_read");
        let mut bad = judge(&spawning, &parse_list(&list).unwrap(), None);
        bad.extend(hidden);
        assert!(bad.is_empty(), "reason: not_listed\n{}", bad.join("\n"));
    }
}
