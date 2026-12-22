// SPDX-License-Identifier: Apache-2.0
//! The problem report in a terminal: shows it, and saves exactly what it showed when the user
//! says so. It never sends anything. `aib-support` runs it, and so does `aibd support`.

use crate::words::Lang;
use crate::{agreed, gather, make, next, save, Choice, Next, Part};
use std::io::{BufRead, IsTerminal, Write};
use std::path::PathBuf;

#[derive(Default)]
struct Asked {
    choice: Choice,
    save: bool,
    out: Option<PathBuf>,
    lang: Option<Lang>,
    aibd: Option<PathBuf>,
    help: bool,
}

/// The command line; `None` when any of it is not understood (nothing is guessed).
fn read(args: impl Iterator<Item = std::ffi::OsString>) -> Option<Asked> {
    let mut a = Asked::default();
    let mut args = args;
    while let Some(arg) = args.next() {
        match arg.to_str()? {
            "--leave-out" => a
                .choice
                .leave_out
                .push(Part::from_id(args.next()?.to_str()?)?),
            "--plugin-names" => a.choice.names = true,
            "--save" => a.save = true,
            "--out" => a.out = Some(args.next()?.into()),
            "--lang" => a.lang = Some(Lang::of(args.next()?.to_str()?)?),
            "--aibd" => a.aibd = Some(args.next()?.into()),
            "--help" | "-h" => a.help = true,
            _ => return None,
        }
    }
    Some(a)
}

/// The language the terminal is set to; English when it says none of the four. Windows sets none
/// of these: there it is `--lang` (aibd knows the page's own language).
fn system_lang() -> Lang {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .find(|v| !v.is_empty())
        .and_then(|v| Lang::of(&v))
        .unwrap_or(Lang::En)
}

/// Exit code: 0 done, 1 could not save, 2 not understood. `aibd`: the program to ask when
/// `--aibd` names none; `builtin`: the plugins built into aibd, when aibd itself asks.
pub fn run(
    args: impl Iterator<Item = std::ffi::OsString>,
    aibd: Option<PathBuf>,
    builtin: Option<&[aib_plugin::Manifest]>,
) -> u8 {
    let Some(a) = read(args) else {
        eprintln!("{}", system_lang().words().usage);
        return 2;
    };
    let lang = a.lang.unwrap_or_else(system_lang);
    let w = lang.words();
    if a.help {
        println!("{}", w.usage);
        return 0;
    }
    let user_home = std::env::home_dir();
    // a home that is set and is no text is not another home: the plugins are then unread
    let home = match std::env::var("EZ2_AIB_HOME") {
        Err(std::env::VarError::NotUnicode(_)) => None,
        said => aib_plugin::home(said.ok().as_deref(), user_home.as_deref()),
    };
    let aibd = a.aibd.or(aibd);
    let now = gather::now();
    let from = gather::Source {
        aibd: aibd.as_deref(),
        home: home.as_deref(),
        builtin,
        version_line: None,
    };
    let facts = gather::here(from, &a.choice, now);
    let report = make(&facts, &a.choice, lang, &gather::account_names());
    let mut out = std::io::stdout().lock();
    if out.write_all(report.text().as_bytes()).is_err() {
        // nobody read it, so it is not saved either
        return 1;
    }
    let person = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    match next(a.save, person) {
        Next::Save => {}
        Next::Stop => return 0,
        Next::Ask => {
            let _ = write!(out, "\n{}", w.ask).and_then(|()| out.flush());
            let mut said = String::new();
            let _ = std::io::stdin().lock().read_line(&mut said);
            if !agreed(&said) {
                let _ = writeln!(out, "{}", w.not_saved);
                return 0;
            }
        }
    }
    let saved = match a.out.or(user_home) {
        Some(folder) => save::save(&folder, now, report.text()),
        None => Err(std::io::ErrorKind::NotFound.into()),
    };
    // said apart from the report, so a report kept with `>` holds nothing else
    match saved {
        Ok(p) => {
            eprintln!("\n{}", w.saved.replace("{file}", &p.display().to_string()));
            0
        }
        Err(e) => {
            eprintln!("\n{}", w.save_failed.replace("{why}", &e.to_string()));
            1
        }
    }
}
