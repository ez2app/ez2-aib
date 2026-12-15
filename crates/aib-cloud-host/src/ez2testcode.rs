//! `ez2-testcode --pub <key.pub> --principal ez2:<customer>:<role> --out <folder> [--days 365]`: one
//! Ez2 host test code (see [`testcode`]). Reads only the public key; writes `<key>-cert.pub` (7 days, or 365),
//! `<key>-10m-cert.pub` (10 minutes) and `ca.pub` into the folder, never over an existing file,
//! and prints the CA fingerprint the host sheet compares. The CA's private half exists only in this
//! process's memory and is wiped before anything is written.

use std::io::Write;
use std::process::ExitCode;

mod testcode;

fn fail(why: &str) -> ExitCode {
    eprintln!("ez2-testcode: {why}");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    const USAGE: &str =
        "usage: --pub <key.pub> --principal ez2:<customer>:<role> --out <folder> [--days 7|365]";
    let (a, days) = match a.as_slice() {
        [first @ .., f, days] if f == "--days" => (first, days.as_str()),
        all => (all, "7"),
    };
    let ([f1, pubp, f2, principal, f3, out], Some(life)) = (a, testcode::life_of(days)) else {
        return fail(USAGE);
    };
    if (f1.as_str(), f2.as_str(), f3.as_str()) != ("--pub", "--principal", "--out") {
        return fail(USAGE);
    }
    let Some(stem) = pubp.strip_suffix(".pub") else {
        return fail("public_key_path_must_end_in_.pub");
    };
    let Some(user) = std::fs::read_to_string(pubp)
        .ok()
        .and_then(|t| testcode::read_pub(&t))
    else {
        return fail("not_an_ed25519_public_key");
    };
    let stem = std::path::Path::new(stem)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("id")
        .to_owned();
    let mut fresh = testcode::Fresh {
        seed: zeroize::Zeroizing::new([0u8; 32]),
        nonces: [[0u8; 32]; 2],
        code: [0u8; 8],
    };
    let filled = getrandom::fill(&mut fresh.seed[..])
        .and_then(|()| getrandom::fill(&mut fresh.nonces[0]))
        .and_then(|()| getrandom::fill(&mut fresh.nonces[1]))
        .and_then(|()| getrandom::fill(&mut fresh.code));
    if filled.is_err() {
        return fail("no_randomness");
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    // the CA lives and is dropped inside make(); only public lines come back
    let Some(t) = testcode::make(&user, principal, life, now, fresh) else {
        return fail("principal_must_be_ez2:<customer>:<role>");
    };
    let dir = std::path::Path::new(out);
    let files = [
        (format!("{stem}-cert.pub"), &t.week),
        (format!("{stem}-10m-cert.pub"), &t.ten_min),
        ("ca.pub".to_owned(), &t.ca_pub),
    ];
    for (name, line) in files {
        let p = dir.join(&name);
        let w = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&p)
            .and_then(|mut f| f.write_all(format!("{line}\n").as_bytes()));
        if w.is_err() {
            return fail(&format!("cannot_write_new_file {name}"));
        }
        println!("wrote {}", p.display());
    }
    println!("CA {}", t.ca_fp);
    ExitCode::SUCCESS
}
