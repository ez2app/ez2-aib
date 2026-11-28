//! `aib-xtask aibd-spawn [--root DIR] [--base REF]`
//!
//! DECISION-guide-nonblocking-ebab8-1128 §七-3 (90856): a page request must not wait on a child
//! program (11-28 GET /api/v1/guide p50 9.1 s = codesign per program, every call). Every file
//! under `crates/aibd/src` that builds a `Command::new` outside test code needs a row in
//! [`LIST`]: `path<TAB>category<TAB>reason`. Categories:
//!   get    on a GET path today (known debt: the row names the route; it may only go away)
//!   act    only from a POST action  ·  bg  only from a timer / thread (the request reads a cache)
//!   boot   CLI, ctl client, install  ·  unsure  not traced to the end yet
//! A new spawning file without a row, or a row for a file that no longer spawns, is refused, so
//! the list follows the code. With `--base REF` a `get` row that REF's list did not have as
//! `get` is refused too: a pull request cannot add a new GET-path spawn by listing it.
//! Only `Command::new` is counted: `thread::Builder::spawn` / `tokio::spawn` start no program,
//! and every program start builds a `Command` first.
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

#[derive(Debug, PartialEq, Eq, Clone)]
pub struct Row {
    pub path: String,
    pub category: String,
}

/// `path<TAB>category<TAB>reason`; `#` comments and blank lines ignored, anything else is an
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
            [path, cat, why]
                if !path.is_empty() && CATEGORIES.contains(cat) && !why.trim().is_empty() =>
            {
                if out.iter().any(|r| r.path == *path) {
                    return Err(format!("{LIST}:{}: {path} is listed twice", i + 1));
                }
                out.push(Row {
                    path: (*path).to_string(),
                    category: (*cat).to_string(),
                });
            }
            _ => {
                return Err(format!(
                    "{LIST}:{}: want path<TAB>{}<TAB>reason, got {t:?}",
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

#[derive(Default)]
struct Count(usize);

impl<'a> Visit<'a> for Count {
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
    fn visit_expr_path(&mut self, p: &'a syn::ExprPath) {
        let s: Vec<String> = p
            .path
            .segments
            .iter()
            .map(|x| x.ident.to_string())
            .collect();
        if s.len() >= 2 && s[s.len() - 2] == "Command" && s[s.len() - 1] == "new" {
            self.0 += 1;
        }
        syn::visit::visit_expr_path(self, p);
    }
    fn visit_macro(&mut self, m: &'a syn::Macro) {
        self.0 += tokens_spawn(m.tokens.clone());
    }
}

/// How many `Command::new` the file builds outside `#[cfg(test)]` / `#[test]` code.
pub fn count_spawns(src: &str) -> Result<usize, String> {
    let f = syn::parse_file(src).map_err(|e| e.to_string())?;
    if is_cfg_test(&f.attrs) {
        return Ok(0);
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
        if !spawning.contains_key(&r.path) {
            bad.push(format!(
                "{}: listed in {LIST} but builds no Command::new any more; remove the row",
                r.path
            ));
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

fn git_show(root: &Path, rev: &str, path: &str) -> Result<String, String> {
    let o = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["show", &format!("{rev}:{path}")])
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !o.status.success() {
        return Err(format!(
            "git show {rev}:{path}: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ));
    }
    String::from_utf8(o.stdout).map_err(|e| e.to_string())
}

pub fn run(root: &Path, args: &[String]) -> u8 {
    let mut root = root.to_path_buf();
    let mut base: Option<String> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match (a.as_str(), it.next()) {
            ("--root", Some(v)) => root = PathBuf::from(v),
            ("--base", Some(v)) => base = Some(v.clone()),
            _ => {
                eprintln!("usage: aib-xtask aibd-spawn [--root DIR] [--base REF]");
                return 2;
            }
        }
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
    let base_list = match base.as_deref().map(|b| git_show(&root, b, LIST)) {
        None => None,
        Some(Ok(t)) => match parse_list(&t) {
            Ok(l) => Some(l),
            Err(e) => {
                eprintln!("aibd-spawn: base {e}");
                return 2;
            }
        },
        // the base has no list yet (the pull request that adds it): this list is the start
        Some(Err(_)) => Some(list.clone()),
    };
    let mut files = Vec::new();
    if let Err(e) = rs_files(&root.join(SRC), &mut files) {
        eprintln!("aibd-spawn: {SRC}: {e}");
        return 2;
    }
    files.sort();
    let mut spawning = BTreeMap::new();
    for f in &files {
        let rel = f
            .strip_prefix(&root)
            .unwrap_or(f)
            .to_string_lossy()
            .replace('\\', "/");
        let n = match std::fs::read_to_string(f)
            .map_err(|e| e.to_string())
            .and_then(|s| count_spawns(&s))
        {
            Ok(n) => n,
            Err(e) => {
                eprintln!("aibd-spawn: {rel}: {e}");
                return 2;
            }
        };
        if n > 0 {
            spawning.insert(rel, n);
        }
    }
    let bad = judge(&spawning, &list, base_list.as_deref());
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
        assert_eq!(count_spawns(src).unwrap(), 4);
        assert_eq!(
            count_spawns("#![cfg(test)]\nfn a() { Command::new(\"x\"); }").unwrap(),
            0
        );
        assert_eq!(
            count_spawns("fn a() { tokio::spawn(async {}); }").unwrap(),
            0
        );
    }

    #[test]
    fn the_list_has_three_fields_a_known_category_and_no_twice() {
        let ok = parse_list("# c\n\na.rs\tget\tGET /x\nb.rs\tboot\tcli\n").unwrap();
        assert_eq!(ok.len(), 2);
        assert_eq!(ok[0].category, "get");
        assert!(parse_list("a.rs\tget\n").is_err());
        assert!(parse_list("a.rs\tfast\twhy\n").is_err());
        assert!(parse_list("a.rs\tget\t \n").is_err());
        assert!(parse_list("a.rs\tget\tx\na.rs\tact\ty\n").is_err());
    }

    fn row(p: &str, c: &str) -> Row {
        Row {
            path: p.into(),
            category: c.into(),
        }
    }

    #[test]
    fn an_unlisted_spawn_a_stale_row_and_a_new_get_row_are_refused() {
        let spawning: BTreeMap<String, usize> =
            [("a.rs".to_string(), 1), ("b.rs".to_string(), 2)].into();
        let list = vec![row("a.rs", "act"), row("b.rs", "get")];
        assert!(judge(&spawning, &list, None).is_empty());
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
        let base = vec![row("a.rs", "act"), row("b.rs", "get")];
        assert!(judge(&spawning, &list, Some(&base)).is_empty());
        let now = vec![row("a.rs", "get"), row("b.rs", "get")];
        let bad = judge(&spawning, &now, Some(&base));
        assert_eq!(bad.len(), 1);
        assert!(bad[0].starts_with("a.rs:"), "{bad:?}");
    }
}
