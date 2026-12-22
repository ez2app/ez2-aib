//! `aib-xtask page-rules [--dir ROOT]`
//!
//! `apps/web/dist/r40/shell.js` is written by `apps/web/tools/r40-split.mjs` from a page that is
//! not in this repository, so it cannot be regenerated here; and new tools are Rust, so the `.mjs`
//! gets no more rules. This step is the one that runs after the generator: every change to the
//! generated file is a row of [`RULES`] (id, the text that is there, the text that replaces it).
//!
//! The file is taken only at two known contents:
//!
//! - [`BASE`] (what the generator wrote): each `old` must be there exactly once when its row is
//!   reached, and the outcome must be [`RESULT`]; then the file and its one line in
//!   `apps/web/tools/r40-gen.sums.json` are written;
//! - [`RESULT`] with that line right: nothing to do.
//!
//! Anything else is refused and nothing is written, so a hand edit of the generated file is never
//! covered up. A new row: go back to the generated file (undo the rows, `git show` of the last
//! generated one), add the row, run this, and put the sha it names into [`RESULT`]. After a new run
//! of the generator: put the new sha into [`BASE`] and do the same.
//!
//! exit: 0 written or already applied, 1 refused, 2 cannot tell (a file could not be read, usage).

use sha2::{Digest, Sha256};
use std::path::Path;

const FILE: &str = "apps/web/dist/r40/shell.js";
const SUMS: &str = "apps/web/tools/r40-gen.sums.json";

/// sha256 (line ends as LF) of the file as the generator wrote it.
const BASE: &str = "4629f684401b6d8c2f624730328d6c641fe9d72dc759df792634a68ad646c8ea";
/// sha256 of the file with every row applied.
const RESULT: &str = "fad6661e37dd57db175d1bf0be8fd64e287e93e7687822682948d1174cc534c4";

struct Rule {
    id: &'static str,
    old: &'static str,
    new: &'static str,
}

const RULES: &[Rule] = &[
    // An opened seat whose model change will ask for the owner is not called unlocked.
    Rule {
        id: "P6b the owner's check is said before",
        old: "${L.some(a=>a.seat==='new'?S.mode==='dgrs':",
        new: "${L.some(a=>window.r40model&&r40model.asks&&r40model.asks(a))||L.some(a=>a.seat==='new'?S.mode==='dgrs':",
    },
    // Another brand and back again: the model (and the seat) chosen before is still there.
    Rule {
        id: "P1 brand round trip",
        old: "const pickBrand=(a,b)=>{if(b===a.brand)return;a.brand=b;a.model=b===S.aidef?S.modef:MODELS[b][0][0];if(a.seat!=='new')a.seat='new'};",
        new: "const pickBrand=(a,b)=>{if(b===a.brand)return;const M=a.bm=a.bm||{},o=M[b];m=u=>a.s.find(x=>x.id===u&&!x.old)?.m||'';M[a.brand]=[a.seat,a.model,m(a.seat)];a.brand=b;a.model=o?o[1]:b===S.aidef?S.modef:MODELS[b][0][0];if(a.seat!=='new')a.seat='new';if(o&&a.s.some(x=>x.id===o[0]&&x.ai===b&&!x.old)){a.seat=o[0];if(o[1]===o[2])a.model=m(o[0])}};",
    },
    // What a model change does to an opened seat is not the same for every brand (r40-model.js).
    Rule {
        id: "P2 hint",
        old: ":s&&a.model!==(s.m||'')?'<p class=\"hint\">會接回同一段對話,改用新的模型。</p>':''};",
        new: ":(t=>t?`<p class=\"hint\">${esc(t)}</p>`:'')(s&&window.r40model&&r40model.hint?r40model.hint(a):'')};",
    },
    // An opened seat: the second brain, the role and the project cannot change; say so, no menu.
    Rule {
        id: "P3 fields that cannot change",
        old: "role:()=>[a.role,ROLES[a.role],'']}[f]();\n return `<button class=\"fd\" data-pick=",
        new: "role:()=>[a.role,ROLES[a.role],'']}[f](),lk=window.r40data&&r40data.lock?r40data.lock(a,f):'';\n if(lk){const t=f==='pj'?T(r40data.pjOf((window.R40_FULL||{})[a.seat]))||'不綁專案':r40data.lockSay(a,f);return `<button class=\"fd off\" type=\"button\" aria-disabled=\"true\" title=\"${FL[f]}:${esc(lk)}\"><em>${FL[f]}</em><b>${esc(t)}</b></button>`}\n return `<button class=\"fd\" data-pick=",
    },
    Rule {
        id: "P3b the side panel says it",
        old: "['seat','brand','model','brain','role'].map(f=>fd(a,f)).join('')}</div>${hint(a)}",
        new: "['seat','brand','model','brain','role'].map(f=>fd(a,f)).join('')}</div>${lkn([a])}${hint(a)}",
    },
    Rule {
        id: "P3c the settings window says it",
        old: "${window.r40src&&r40src.row?r40src.row(o.code,panel):''}</div>${hint(c)}",
        new: "${window.r40src&&r40src.row?r40src.row(o.code,panel):''}</div>${lkn([c])}${hint(c)}",
    },
    // 「全部改成同一個」: other brands and what cannot change stay as they are, with their count.
    Rule {
        id: "P4 all the same, where it can be",
        old: "S.A.forEach(a=>{if(p.u==='*'?S.as.has(a.u):a.u===p.u)put(a)});",
        new: "{let no=0;S.A.forEach(a=>{if(p.u!=='*'){if(a.u===p.u)put(a);return}if(!S.as.has(a.u))return;if(p.f==='model'?v.slice(0,v.indexOf(':'))!==a.brand:a.seat!=='new'){no++;return}put(a)});S.mn=p.u==='*'&&window.r40data&&r40data.mulNote?r40data.mulNote(p.f,no):''}",
    },
    Rule {
        id: "P5 the note beside it",
        old: "aria-haspopup=\"dialog\">${FL[f]}</button>`).join('')}</div>`:''}<div class=\"tbl thin\">",
        new: "aria-haspopup=\"dialog\">${FL[f]}</button>`).join('')}${S.mn?`<span class=\"sm dim\" role=\"status\">${esc(S.mn)}</span>`:''}</div>`:''}${lkn(L)}<div class=\"tbl thin\">",
    },
    Rule {
        id: "P5b a new window has no old note",
        old: "review(){S.rp=0;review()}",
        new: "review(){S.rp=0;S.mn='';review()}",
    },
    // Whether some of them will wait in line is said before the button is pressed.
    Rule {
        id: "P6 the line before opening",
        old: "<span class=\"dim sm\">第 ${pg*10+1}–${Math.min(L.length,pg*10+10)} 位,共 ${L.length} 位</span></nav>`:''}<div class=\"acts\">",
        new: "<span class=\"dim sm\">第 ${pg*10+1}–${Math.min(L.length,pg*10+10)} 位,共 ${L.length} 位</span></nav>`:''}${(t=>t?`<p class=\"hint\" role=\"status\">${esc(t)}</p>`:'')(window.r40data&&r40data.queueNote?r40data.queueNote(L,S.open):'')}<div class=\"acts\">",
    },
    Rule {
        id: "P7 which place in line",
        old: "if(o.st!=='ok')return['load','開啟中…'];if(CW?.f",
        new: "const qa=o.st==='ok'?CW?.f.contentWindow?.__seatQueueAt?.(o.code):0;if(qa>0)return['load',r40data.queueAt(qa)];if(o.st!=='ok')return['load','開啟中…'];if(CW?.f",
    },
    Rule {
        id: "P3a one line under the fields",
        old: "function fd(a,f){",
        new: "const lkn=L=>(t=>t?`<p class=\"hint\">${esc(t)}</p>`:'')(window.r40data&&r40data.lockNote?r40data.lockNote(L):'');\nfunction fd(a,f){",
    },
];

fn sha(text: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for b in Sha256::digest(text.as_bytes()) {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// `old` is in `text` exactly once ⇒ the text with `new` in its place.
fn once(text: &str, id: &str, old: &str, new: &str) -> Result<String, String> {
    match text.matches(old).count() {
        1 => Ok(text.replacen(old, new, 1)),
        n => Err(format!(
            "{id}: the text to replace is there {n} times, want 1"
        )),
    }
}

fn apply(text: &str, rules: &[Rule]) -> Result<String, String> {
    rules
        .iter()
        .try_fold(text.to_string(), |t, r| once(&t, r.id, r.old, r.new))
}

#[derive(Debug, PartialEq, Eq)]
enum Done {
    /// The new page file and the new sums file.
    Write {
        page: String,
        sums: String,
    },
    Already,
}

/// What to do with the page file and the sums file (both with LF line ends).
fn plan(page: &str, sums: &str, rules: &[Rule], base: &str, result: &str) -> Result<Done, String> {
    let now = sha(page);
    if now == result {
        return match sums.matches(result).count() {
            1 => Ok(Done::Already),
            n => Err(format!("{SUMS}: {result} is there {n} times, want 1")),
        };
    }
    if now != base {
        return Err(format!(
            "{FILE} is {now}: not what the generator wrote ({base}) and not that with every row \
             applied ({result}); it was changed by hand, or a row was added without going back to \
             the generated file"
        ));
    }
    let new = apply(page, rules)?;
    let got = sha(&new);
    if got != result {
        return Err(format!(
            "every row applied gives {got}, RESULT says {result}"
        ));
    }
    let sums = once(sums, SUMS, base, result)?;
    Ok(Done::Write { page: new, sums })
}

fn read(root: &Path, rel: &str) -> Result<String, String> {
    std::fs::read_to_string(root.join(rel))
        .map(|t| t.replace("\r\n", "\n")) // a Windows checkout may have CRLF
        .map_err(|e| format!("{rel}: {e}"))
}

fn step(root: &Path, rules: &[Rule], base: &str, result: &str) -> Result<Done, (u8, String)> {
    let page = read(root, FILE).map_err(|e| (2, e))?;
    let sums = read(root, SUMS).map_err(|e| (2, e))?;
    let done = plan(&page, &sums, rules, base, result).map_err(|e| (1, e))?;
    if let Done::Write { page, sums } = &done {
        for (rel, text) in [(FILE, page), (SUMS, sums)] {
            std::fs::write(root.join(rel), text).map_err(|e| (2, format!("{rel}: {e}")))?;
        }
    }
    Ok(done)
}

pub fn run(rest: &[String]) -> u8 {
    let root = match rest {
        [] => ".",
        [flag, dir] if flag == "--dir" => dir.as_str(),
        _ => {
            eprintln!("usage: aib-xtask page-rules [--dir ROOT]");
            return 2;
        }
    };
    match step(Path::new(root), RULES, BASE, RESULT) {
        Ok(Done::Already) => {
            println!("page-rules: already applied ({} rows)", RULES.len());
            0
        }
        Ok(Done::Write { .. }) => {
            println!("page-rules: {} rows applied to {FILE}", RULES.len());
            0
        }
        Err((code, e)) => {
            eprintln!("page-rules: {e}");
            code
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: &[Rule] = &[
        Rule {
            id: "a",
            old: "one",
            new: "ONE",
        },
        Rule {
            id: "b",
            old: "ONE two",
            new: "three",
        },
    ];

    fn sums(of: &str) -> String {
        format!(
            "{{\n  \"other\": \"{}\",\n  \"shell.js\": \"{of}\"\n}}\n",
            sha("other")
        )
    }

    fn dir(page: &str, sums: &str) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for (rel, text) in [(FILE, page), (SUMS, sums)] {
            let p = d.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        d
    }

    fn both(d: &tempfile::TempDir) -> (String, String) {
        (read(d.path(), FILE).unwrap(), read(d.path(), SUMS).unwrap())
    }

    #[test]
    fn rows_apply_in_order_and_one_sum_changes() {
        let (base, result) = (sha("one two\n"), sha("three\n"));
        let d = dir("one two\n", &sums(&base));
        let got = step(d.path(), R, &base, &result).unwrap();
        assert!(matches!(got, Done::Write { .. }));
        assert_eq!(both(&d), ("three\n".to_string(), sums(&result)));
        // the second run changes nothing
        assert_eq!(step(d.path(), R, &base, &result), Ok(Done::Already));
        assert_eq!(both(&d), ("three\n".to_string(), sums(&result)));
    }

    #[test]
    fn a_windows_checkout_is_the_same_file() {
        let (base, result) = (sha("one two\n"), sha("three\n"));
        let d = dir("one two\r\n", &sums(&base).replace('\n', "\r\n"));
        assert!(step(d.path(), R, &base, &result).is_ok());
        assert_eq!(both(&d), ("three\n".to_string(), sums(&result)));
    }

    #[test]
    fn refusals_write_nothing() {
        let result = sha("three\n");
        for (page, base, want) in [
            // not there, and there twice
            (
                "two\n",
                sha("two\n"),
                "a: the text to replace is there 0 times",
            ),
            (
                "one one two\n",
                sha("one one two\n"),
                "a: the text to replace is there 2 times",
            ),
            // changed by hand
            ("one two!\n", sha("one two\n"), "changed by hand"),
            // the rows give something else than the pinned outcome
            ("one two.\n", sha("one two.\n"), "RESULT says"),
        ] {
            let s = sums(&base);
            let d = dir(page, &s);
            let (code, e) = step(d.path(), R, &base, &result).unwrap_err();
            assert_eq!(code, 1);
            assert!(e.contains(want), "{e}");
            assert_eq!(both(&d), (page.to_string(), s));
        }
    }

    #[test]
    fn the_sums_file_must_name_the_sha_once() {
        let (base, result) = (sha("one two\n"), sha("three\n"));
        for s in ["{}".to_string(), sums(&base) + &base] {
            let d = dir("one two\n", &s);
            assert!(step(d.path(), R, &base, &result).is_err());
            assert_eq!(both(&d), ("one two\n".to_string(), s));
        }
        // applied, but the sums file still names the generated one
        let d = dir("three\n", &sums(&base));
        assert!(step(d.path(), R, &base, &result).is_err());
    }

    #[test]
    fn a_missing_file_is_not_a_refusal() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(step(d.path(), R, "x", "y").unwrap_err().0, 2);
    }

    /// The file in the repository is the generated one plus the rows, nothing else: taking the
    /// rows out again (last one first) gives the generated file back, byte for byte.
    #[test]
    fn the_shipped_page_is_the_generated_one_plus_the_rows() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let page = read(&root, FILE).unwrap();
        let sums = read(&root, SUMS).unwrap();
        assert_eq!(plan(&page, &sums, RULES, BASE, RESULT), Ok(Done::Already));
        let back = RULES
            .iter()
            .rev()
            .try_fold(page, |t, r| once(&t, r.id, r.new, r.old))
            .unwrap();
        assert_eq!(sha(&back), BASE);
    }
}
