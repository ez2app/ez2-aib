//! Developer checks for the AIB 2.0 workspace. Not shipped.
//!
//! `aib-xtask purity <crate-dir>` checks aib-core's source on the syntax tree
//! (ADR 0001, review by @3f312 on 11-07: a line-based check was fooled by
//! `/* #[cfg(test)] */ extern crate std as sneaky;`). Comments do not exist
//! in a token stream, so they cannot disguise anything here.
//!
//! Rules, each with its own reason string (the self-test requires the right
//! reason, not just a failure):
//!
//! - `lib.rs` keeps `#![no_std]` and `#![forbid(unsafe_code)]`.
//! - `extern crate std` only as an item whose cfg is exactly `#[cfg(test)]`.
//!   Every `extern crate std` token sequence in a file (including macro
//!   bodies) must be one of those items, so a macro cannot emit it.
//! - cfg predicates (`#[cfg]`, `#[cfg_attr]`, `cfg!`, also inside macros) may
//!   only use `test`, `debug_assertions`, `doc` and `feature`. Anything else
//!   (`target_*`, `unix`, `windows`, `panic`, …) can differ between the host
//!   and another build and is refused.
//! - no `include!` and no `#[path]`: both compile code the walk over `src/`
//!   would not see.

mod aibd_spawn;
mod ci_catchup;
mod ci_scope;
mod deps;
mod docs_only;
mod docs_only_ci;
mod invisible;
mod ip_literals;
mod knife_affected;
mod knife_anchors;
mod knife_baseline;
mod knife_compile;
mod knife_control;
mod knife_count;
mod knife_here;
mod knife_migr;
mod knife_names;
mod knife_os;
mod knife_precheck;
mod knife_shards;
mod knife_spec;
mod knife_testname;
mod no_new_python;
mod prepr;
mod release_wf;
// a test module (clippy reads `#[cfg(test)]` literally for allow-unwrap-in-tests);
// the file itself is Unix only
#[cfg(test)]
mod run_knives;
mod tidy_scan;
mod ui_words;

const KNIFE_AFFECTED_USAGE: &str = "aib-xtask knife-affected --event NAME --base SHA --head SHA [--job ID]... [--source FILE | --source=FILE]... [--drop-step TEXT]... [--metadata FILE] [--changed FILE] [--span-seconds N] [--ledger FILE] [--repo OWNER/NAME] [--run-id N] [--attempt N] [--check CELL] [--skip-out FILE] [ROOT]";

use proc_macro2::{Delimiter, TokenStream, TokenTree};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const ALLOWED_CFG: &[&str] = &["test", "debug_assertions", "doc", "feature"];
const CFG_COMBINATORS: &[&str] = &["any", "all", "not"];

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

fn ident_is(t: Option<&TokenTree>, s: &str) -> bool {
    matches!(t, Some(TokenTree::Ident(i)) if i == s)
}

/// Idents of a cfg predicate that are not allowed.
fn bad_cfg_idents(pred: TokenStream, out: &mut Vec<String>) {
    for t in pred {
        match t {
            TokenTree::Ident(i) => {
                let s = i.to_string();
                if !ALLOWED_CFG.contains(&s.as_str()) && !CFG_COMBINATORS.contains(&s.as_str()) {
                    out.push(s);
                }
            }
            TokenTree::Group(g) => bad_cfg_idents(g.stream(), out),
            _ => {}
        }
    }
}

/// `cfg_attr(PRED, attrs...)`: only PRED is a predicate.
fn cfg_attr_predicate(args: TokenStream) -> TokenStream {
    args.into_iter()
        .take_while(|t| !matches!(t, TokenTree::Punct(p) if p.as_char() == ','))
        .collect()
}

#[derive(Default)]
struct Scan {
    extern_std: usize,
    errors: Vec<String>,
}

/// Token-level pass over a whole file, macro bodies included.
fn scan_tokens(ts: TokenStream, scan: &mut Scan) {
    let toks: Vec<TokenTree> = ts.into_iter().collect();
    for (i, t) in toks.iter().enumerate() {
        match t {
            TokenTree::Ident(id) if id == "extern" => {
                if ident_is(toks.get(i + 1), "crate") && ident_is(toks.get(i + 2), "std") {
                    scan.extern_std += 1;
                }
            }
            TokenTree::Ident(id) if id == "include" => {
                if matches!(toks.get(i + 1), Some(TokenTree::Punct(p)) if p.as_char() == '!') {
                    scan.errors
                        .push("include! pulls in code outside the scanned files".into());
                }
            }
            // `cfg!(...)`
            TokenTree::Ident(id) if id == "cfg" => {
                if let (Some(TokenTree::Punct(p)), Some(TokenTree::Group(g))) =
                    (toks.get(i + 1), toks.get(i + 2))
                {
                    if p.as_char() == '!' {
                        check_pred(g.stream(), scan);
                    }
                }
            }
            TokenTree::Group(g) => {
                if g.delimiter() == Delimiter::Bracket {
                    check_attr(g.stream(), scan);
                }
                scan_tokens(g.stream(), scan);
            }
            _ => {}
        }
    }
}

fn check_pred(pred: TokenStream, scan: &mut Scan) {
    let mut bad = Vec::new();
    bad_cfg_idents(pred, &mut bad);
    for b in bad {
        scan.errors
            .push(format!("platform-dependent cfg predicate `{b}`"));
    }
}

/// The inside of `#[...]` / `#![...]`.
fn check_attr(attr: TokenStream, scan: &mut Scan) {
    let toks: Vec<TokenTree> = attr.into_iter().collect();
    match (toks.first(), toks.get(1)) {
        (Some(TokenTree::Ident(id)), Some(TokenTree::Group(g))) if id == "cfg" => {
            check_pred(g.stream(), scan)
        }
        (Some(TokenTree::Ident(id)), Some(TokenTree::Group(g))) if id == "cfg_attr" => {
            check_pred(cfg_attr_predicate(g.stream()), scan)
        }
        (Some(TokenTree::Ident(id)), Some(TokenTree::Punct(p)))
            if id == "path" && p.as_char() == '=' =>
        {
            scan.errors
                .push("#[path] loads a module file outside the scanned tree".into());
        }
        _ => {}
    }
}

fn is_cfg_test(attr: &syn::Attribute) -> bool {
    attr.path().is_ident("cfg") && attr.parse_args::<syn::Ident>().is_ok_and(|i| i == "test")
}

/// Syntax-tree pass: `extern crate std` items that are really `#[cfg(test)]`.
fn approved_extern_std(file: &syn::File, errors: &mut Vec<String>) -> usize {
    struct V<'a> {
        ok: usize,
        errors: &'a mut Vec<String>,
    }
    impl<'ast> syn::visit::Visit<'ast> for V<'_> {
        fn visit_item_extern_crate(&mut self, i: &'ast syn::ItemExternCrate) {
            if i.ident == "std" {
                let cfgs: Vec<_> = i
                    .attrs
                    .iter()
                    .filter(|a| a.path().is_ident("cfg") || a.path().is_ident("cfg_attr"))
                    .collect();
                if cfgs.len() == 1 && is_cfg_test(cfgs[0]) {
                    self.ok += 1;
                } else {
                    self.errors
                        .push("extern crate std outside #[cfg(test)]".into());
                }
            }
        }
    }
    let mut v = V { ok: 0, errors };
    syn::visit::visit_file(&mut v, file);
    v.ok
}

fn has_inner(file: &syn::File, want: &str) -> bool {
    file.attrs.iter().any(|a| {
        matches!(a.style, syn::AttrStyle::Inner(_)) && quote_attr(a).replace(' ', "") == want
    })
}

fn quote_attr(a: &syn::Attribute) -> String {
    use quote::ToTokens;
    a.meta.to_token_stream().to_string()
}

fn purity(crate_dir: &Path) -> Vec<String> {
    let mut errs = Vec::new();
    let src = crate_dir.join("src");
    let mut files = Vec::new();
    if let Err(e) = rs_files(&src, &mut files) {
        return vec![format!("cannot list {}: {e}", src.display())];
    }
    files.sort();
    for f in &files {
        let text = match std::fs::read_to_string(f) {
            Ok(t) => t,
            Err(e) => {
                errs.push(format!("{}: unreadable: {e}", f.display()));
                continue;
            }
        };
        let file = match syn::parse_file(&text) {
            Ok(x) => x,
            Err(e) => {
                errs.push(format!("{}: does not parse: {e}", f.display()));
                continue;
            }
        };
        let mut local = Vec::new();
        if f.file_name().is_some_and(|n| n == "lib.rs") {
            if !has_inner(&file, "no_std") {
                local.push("lib.rs lost #![no_std]".to_string());
            }
            if !has_inner(&file, "forbid(unsafe_code)") {
                local.push("lib.rs lost #![forbid(unsafe_code)]".to_string());
            }
        }
        let approved = approved_extern_std(&file, &mut local);
        let mut scan = Scan::default();
        match text.parse::<TokenStream>() {
            Ok(ts) => scan_tokens(ts, &mut scan),
            Err(e) => local.push(format!("does not tokenize: {e}")),
        }
        if scan.extern_std > approved && !local.iter().any(|e| e.starts_with("extern crate std")) {
            local.push("extern crate std emitted by a macro".into());
        }
        local.append(&mut scan.errors);
        local.sort();
        local.dedup();
        errs.extend(local.into_iter().map(|e| format!("{}: {e}", f.display())));
    }
    errs
}

/// `cargo metadata --format-version 1 --no-deps` (nothing is built).
fn metadata(manifest: Option<&str>) -> Option<serde_json::Value> {
    let mut c =
        std::process::Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    c.args(["metadata", "--format-version", "1", "--no-deps"]);
    if let Some(m) = manifest {
        c.args(["--manifest-path", m]);
    }
    match c.output() {
        Ok(o) if o.status.success() => serde_json::from_slice(&o.stdout).ok(),
        _ => None,
    }
}

/// `tidy-scan [--json] [--root R] [--baseline FILE] [--nodes FILE]`: report only (rc 0
/// complete, 1 partial or a file given that cannot be read, 2 usage / nothing could run).
/// The `TIDY …` line goes to stdout in text mode and to stderr with `--json`. `--nodes`
/// (path prefix → plan node) fills each item's optional `node` (S79 C7).
fn tidy_scan_cmd(rest: &[String]) -> ExitCode {
    let (mut json, mut root, mut baseline) = (false, ".".to_string(), None);
    let mut nodes_path: Option<String> = None;
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
            "--root" => match it.next() {
                Some(r) => root = r.clone(),
                None => return usage(),
            },
            "--baseline" => match it.next() {
                Some(b) => baseline = Some(b.clone()),
                None => return usage(),
            },
            "--nodes" => match it.next() {
                Some(n) => nodes_path = Some(n.clone()),
                None => return usage(),
            },
            _ => return usage(),
        }
    }
    let root = Path::new(&root);
    let manifest = root.join("Cargo.toml").display().to_string();
    let report = tidy_scan::scan(root, metadata(Some(&manifest)).as_ref());
    let (keys, shown) = match &baseline {
        None => (None, "none".to_string()),
        Some(p) => match std::fs::read_to_string(p)
            .ok()
            .and_then(|t| tidy_scan::baseline_keys(&t))
        {
            Some(k) => (Some(k), p.clone()),
            None => (None, "unreadable".to_string()),
        },
    };
    let (nodes, nodes_shown) = match &nodes_path {
        None => (None, "none".to_string()),
        Some(p) => match std::fs::read_to_string(p)
            .ok()
            .and_then(|t| tidy_scan::parse_nodes(&t))
        {
            Some(m) => (Some(m), p.clone()),
            None => (None, "unreadable".to_string()),
        },
    };
    let line = report.tidy_line(keys.as_ref(), &shown);
    if json {
        println!(
            "{}",
            report.to_json(keys.as_ref(), &shown, nodes.as_ref(), &nodes_shown)
        );
        eprintln!("{line}");
    } else {
        for i in &report.items {
            println!(
                "{:<9} {:<17} {:<6} {}  {}",
                i.group, i.kind, i.reliability, i.key, i.evidence
            );
        }
        for s in &report.sections {
            println!("section {} {}: {}", s.name, s.status, s.scanned);
            for n in &s.not_scanned {
                println!("  not scanned: {n}");
            }
        }
        println!("{line}");
    }
    match report.status() {
        "complete"
            if (baseline.is_none() || keys.is_some())
                && (nodes_path.is_none() || nodes.is_some()) =>
        {
            ExitCode::SUCCESS
        }
        "failed" => ExitCode::from(2),
        _ => ExitCode::from(1),
    }
}

/// `ci-scope [--json] [--root R] EVENT BASE HEAD` (S66-scope s1, shadow): prints the
/// `$GITHUB_OUTPUT` lines, or one JSON line for the ledger. Always exit 0 once the arguments parse:
/// the shadow version only says; an unreadable repo is `full` with why=unreadable.
fn ci_scope_cmd(args: &[String]) -> ExitCode {
    let mut json = false;
    let mut root = String::from(".");
    let mut pos: Vec<&str> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
            "--root" => match it.next() {
                Some(r) => root = r.clone(),
                None => return usage(),
            },
            o if o.starts_with("--") => return usage(),
            p => pos.push(p),
        }
    }
    let [event, base, head] = pos.as_slice() else {
        return usage();
    };
    let v = ci_scope::run(Path::new(&root), event, base, head);
    if json {
        println!("{}", v.to_json(event, base, head));
    } else {
        print!("{}", v.lines());
    }
    eprintln!("ci-scope: {} ({}): {}", v.scope, v.why, v.detail);
    ExitCode::SUCCESS
}

fn usage() -> ExitCode {
    eprintln!(
        "usage: aib-xtask purity <crate-dir> | deps [--manifest-path P] | knife-anchors [ROOT] | knife-os [ROOT] | knife-names [--list] [ROOT] | knife-compile <knife-tsv> [ROOT] \
         | knife-spec [--job ID] [--step NAME] [--source FILE] [--shard I/N] [--list] [ROOT] \
         | tidy-scan [--json] [--root R] [--baseline FILE] [--nodes FILE] \
         | ci-scope [--json] [--root R] EVENT BASE HEAD \
         | no-new-python --base <ref> [--head <ref>] [--exceptions-from <ref>] \
         | aibd-spawn [--root DIR] (--base REF [--bootstrap] | --counts) \
         | ui-words --base <ref> [--head <ref>] [--list-from <ref>] [--all] | ci-catchup --repo OWNER/NAME [--branch B] [--workflow-path P] [--max-reruns N] | docs-only decide|rust-ci|check|md-tests|rust-tests … | docs-only-ci [--rust] [ROOT] | invisible-chars [ROOT] | prepr [--repo DIR] [--base REF] [--run-tests] [--json] | release-wf [--no-skip] [ROOT]"
    );
    eprintln!("       {KNIFE_AFFECTED_USAGE}");
    eprintln!("       aib-xtask knife-shards plan --shards N --secs FILE --list FILE | knife-shards secs LOG...");
    eprintln!("       {}", knife_precheck::USAGE);
    eprintln!("       {}", knife_control::USAGE);
    eprintln!("       {}", knife_here::USAGE);
    eprintln!("       {}", knife_count::USAGE);
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [cmd, dir] if cmd == "purity" => {
            let errs = purity(Path::new(dir));
            if errs.is_empty() {
                ExitCode::SUCCESS
            } else {
                for e in errs {
                    eprintln!("purity: {e}");
                }
                ExitCode::FAILURE
            }
        }
        [cmd, rest @ ..] if cmd == "deps" => {
            let manifest = match rest {
                [flag, path] if flag == "--manifest-path" => Some(path.as_str()),
                _ => None,
            };
            let Some(meta) = metadata(manifest) else {
                eprintln!("deps: cargo metadata failed");
                return ExitCode::FAILURE;
            };
            let mut errs = deps::check(&meta);
            errs.extend(deps::check_own(&meta));
            if errs.is_empty() {
                println!(
                    "aib-sys dependents: ok (only {}); aib-sys own deps: ok ({} on the list)",
                    deps::SYS_ALLOWED.join(", "),
                    deps::SYS_OWN_DEPS.len()
                );
                ExitCode::SUCCESS
            } else {
                for e in errs {
                    eprintln!("deps: {e}");
                }
                ExitCode::FAILURE
            }
        }
        [cmd, rest @ ..] if cmd == "ui-words" => {
            ExitCode::from(ui_words::run(Path::new("."), rest))
        }
        [cmd, rest @ ..] if cmd == "aibd-spawn" => {
            ExitCode::from(aibd_spawn::run(Path::new("."), rest))
        }
        [cmd, rest @ ..] if cmd == "ci-catchup" => ExitCode::from(ci_catchup::run(rest)),
        [cmd, rest @ ..] if cmd == "docs-only" => ExitCode::from(docs_only::run(rest)),
        [cmd, rest @ ..] if cmd == "docs-only-ci" => ExitCode::from(docs_only_ci::run(rest)),
        [cmd, rest @ ..] if cmd == "ip-literals" => ExitCode::from(ip_literals::run(rest)),
        [cmd, rest @ ..] if cmd == "invisible-chars" => ExitCode::from(invisible::run(rest)),
        [cmd, rest @ ..] if cmd == "prepr" => ExitCode::from(prepr::run(rest)),
        [cmd, rest @ ..] if cmd == "release-wf" => ExitCode::from(release_wf::run(rest)),
        [cmd, rest @ ..] if cmd == "no-new-python" => {
            ExitCode::from(no_new_python::run(Path::new("."), rest))
        }
        [cmd] if cmd == "knife-anchors" => ExitCode::from(knife_anchors::run(Path::new("."))),
        [cmd, root] if cmd == "knife-anchors" => {
            ExitCode::from(knife_anchors::run(Path::new(root)))
        }
        [cmd] if cmd == "knife-os" => ExitCode::from(knife_os::run(Path::new("."))),
        [cmd, root] if cmd == "knife-os" => ExitCode::from(knife_os::run(Path::new(root))),
        [cmd, rest @ ..] if cmd == "knife-names" => match rest {
            [] => ExitCode::from(knife_names::run(Path::new("."), false)),
            [f] if f == "--list" => ExitCode::from(knife_names::run(Path::new("."), true)),
            [root] => ExitCode::from(knife_names::run(Path::new(root), false)),
            [f, root] if f == "--list" => ExitCode::from(knife_names::run(Path::new(root), true)),
            _ => {
                eprintln!("usage: aib-xtask knife-names [--list] [ROOT]");
                ExitCode::from(2)
            }
        },
        [cmd, tsv] if cmd == "knife-compile" => {
            ExitCode::from(knife_compile::run(Path::new("."), Path::new(tsv)))
        }
        [cmd, tsv, root] if cmd == "knife-compile" => {
            ExitCode::from(knife_compile::run(Path::new(root), Path::new(tsv)))
        }
        [cmd, rest @ ..] if cmd == "knife-shards" => ExitCode::from(knife_shards::run(rest)),
        [cmd, rest @ ..] if cmd == "knife-precheck" => ExitCode::from(knife_precheck::run(rest)),
        [cmd, rest @ ..] if cmd == "knife-control" => ExitCode::from(knife_control::run(rest)),
        [cmd, sub, rest @ ..] if cmd == "knife-count" && sub == "check" => {
            ExitCode::from(knife_count::run(rest))
        }
        [cmd, rest @ ..] if cmd == "knife-count" => ExitCode::from(knife_here::run(rest)),
        [cmd, rest @ ..] if cmd == "knife-baseline" => ExitCode::from(knife_baseline::run(rest)),
        [cmd, rest @ ..] if cmd == "tidy-scan" => tidy_scan_cmd(rest),
        [cmd, rest @ ..] if cmd == "ci-scope" => ci_scope_cmd(rest),
        [cmd, rest @ ..] if cmd == "knife-spec" => match knife_spec_args(rest) {
            Ok((root, sel, list)) => ExitCode::from(knife_spec::run(Path::new(&root), &sel, list)),
            Err(e) => {
                eprintln!("knife-spec: {e}");
                eprintln!(
                    "usage: aib-xtask knife-spec [--job ID] [--step NAME] [--source FILE] [--shard I/N] [--list] [ROOT]"
                );
                ExitCode::from(2)
            }
        },
        [cmd, rest @ ..] if cmd == "knife-affected" => match knife_affected::parse_args(rest) {
            Ok(o) => ExitCode::from(knife_affected::run(&o)),
            Err(e) => {
                eprintln!("knife-affected: {e}");
                eprintln!("usage: {KNIFE_AFFECTED_USAGE}");
                ExitCode::from(2)
            }
        },
        _ => usage(),
    }
}

/// `knife-spec` options ⇒ (root, selection, list).
fn knife_spec_args(args: &[String]) -> Result<(String, knife_spec::Select, bool), String> {
    let mut sel = knife_spec::Select::default();
    let mut list = false;
    let mut root: Option<String> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = |what: &str| it.next().cloned().ok_or(format!("{what} needs a value"));
        match a.as_str() {
            "--job" => sel.job = Some(val("--job")?),
            "--step" => sel.step = Some(val("--step")?),
            "--source" => sel.source = Some(val("--source")?),
            "--shard" => sel.shard = Some(knife_spec::parse_shard(&val("--shard")?)?),
            "--list" => list = true,
            o if o.starts_with('-') => return Err(format!("unknown option {o}")),
            r if root.is_none() => root = Some(r.to_string()),
            r => return Err(format!("one ROOT only, got another: {r}")),
        }
    }
    Ok((root.unwrap_or_else(|| ".".into()), sel, list))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(src: &str) -> Vec<String> {
        let d = std::env::temp_dir().join(format!(
            "aib-xtask-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(
            d.join("src/lib.rs"),
            format!("#![no_std]\n#![forbid(unsafe_code)]\n{src}\n"),
        )
        .unwrap();
        let r = purity(&d);
        let _ = std::fs::remove_dir_all(&d);
        r
    }

    fn reason(src: &str) -> String {
        check(src).join("\n")
    }

    #[test]
    fn clean_and_test_only_std_pass() {
        assert_eq!(
            check("#[cfg(test)]\nextern crate std;\npub fn f() {}"),
            Vec::<String>::new()
        );
        assert_eq!(
            check("#[cfg(any(test, feature = \"x\"))]\npub fn f() {}"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn comment_disguised_cfg_test_is_caught() {
        let r = reason("/* #[cfg(test)] */\nextern crate std as sneaky;");
        assert!(r.contains("extern crate std outside #[cfg(test)]"), "{r}");
    }

    #[test]
    fn macro_emitted_extern_std_is_caught() {
        let r = reason("macro_rules! m { () => { extern crate std as s; } }\nm!();");
        assert!(r.contains("extern crate std emitted by a macro"), "{r}");
    }

    #[test]
    fn target_cfg_edges_are_caught() {
        for (src, bad) in [
            (
                "#[cfg(target_arch = \"aarch64\")]\nextern crate std;",
                "target_arch",
            ),
            (
                "#[cfg(not(target_os = \"none\"))]\npub fn f() {}",
                "target_os",
            ),
            ("#[cfg_attr(unix, derive(Debug))]\npub struct S;", "unix"),
            ("pub fn w() -> bool { cfg!(windows) }", "windows"),
            (
                "macro_rules! m { () => { #[cfg(panic = \"unwind\")] pub fn f() {} } }",
                "panic",
            ),
        ] {
            let r = reason(src);
            assert!(
                r.contains(&format!("platform-dependent cfg predicate `{bad}`")),
                "{src}: {r}"
            );
        }
    }

    #[test]
    fn include_and_path_are_caught() {
        assert!(reason("include!(\"../x.rs\");").contains("include!"));
        assert!(reason("#[path = \"../../x.rs\"]\nmod x;").contains("#[path]"));
    }

    #[test]
    fn lost_crate_attributes_are_caught() {
        let d = std::env::temp_dir().join(format!("aib-xtask-attrs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("src/lib.rs"), "// #![no_std]\npub fn f() {}\n").unwrap();
        let r = purity(&d).join("\n");
        let _ = std::fs::remove_dir_all(&d);
        assert!(
            r.contains("lost #![no_std]") && r.contains("lost #![forbid(unsafe_code)]"),
            "{r}"
        );
    }
}
