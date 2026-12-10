//! `ez2-host-gate --customer <c> --role <r>` (or `--check-tables [--dir <d>]`, root's read-only check; `--try <dir> <customer> <role> <command>` on fake tables): the forced command of the Ez2 host account (see
//! [`gate`]). Reads `SSH_ORIGINAL_COMMAND`, the customer's root-owned table under
//! `/etc/ez2/customers`, answers on stdout, exit 0 / 2.

use std::process::ExitCode;

#[cfg(unix)]
mod dns_check;
#[cfg(unix)]
mod gate;
#[cfg(unix)]
mod signedplan;
#[cfg(unix)]
mod site_operation_dispatch;
// the stage's reading side (`staged`) is root's worker's, in aib-cloud-host
#[cfg(unix)]
#[allow(dead_code)]
mod site_push_plan;
#[cfg(unix)]
#[allow(dead_code)]
mod site_push_stage;

#[cfg(unix)]
fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    // root's own read-only check of every table (ebab8 11-30; 6770f: `--dir` so the sheet checks
    // the new tables in a staging folder before they replace the live ones): no certificate, no
    // container, no serial book. The principal file's forced command never carries these.
    let check_dir = match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--check-tables"] => Some(std::path::PathBuf::from("/etc/ez2/customers")),
        ["--check-tables", "--dir", d] => Some(std::path::PathBuf::from(d)),
        _ => None,
    };
    if let Some(dir) = check_dir {
        let (out, rc) = gate::check_tables(&dir, gate::TableRule::host(0));
        print!("{out}");
        return ExitCode::from(rc);
    }
    // 90856's receipts on a test machine (ebab8 11-30): one action against a folder of fake tables
    // owned by whoever runs it, the host never asked (every container part `unknown`), no
    // certificate, no journal. Reached only by someone who can already run programs as this
    // account; the forced command's fixed arguments never carry it.
    if let ["--try", dir, customer, role, command] =
        a.iter().map(String::as_str).collect::<Vec<_>>()[..]
    {
        let (out, rc) = gate::try_on(std::path::Path::new(dir), customer, role, command);
        print!("{out}");
        return ExitCode::from(rc);
    }
    let Some((customer, role)) = gate::args(&a) else {
        let _ = gate::journal("action=refused bad_arguments");
        println!("{}", gate::REFUSED);
        return ExitCode::from(2);
    };
    let command = std::env::var("SSH_ORIGINAL_COMMAND").ok();
    // sshd ExposeAuthInfo (PermitUserEnvironment no, no AcceptEnv: 3e53b r2 N6): the certificate
    // sshd accepted, for the serial rule and the audit line
    let cert = std::env::var_os("SSH_USER_AUTH")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| gate::cert_of(&t));
    // the gate's own account owns the serial book; /proc/self belongs to this process's user
    let me = {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata("/proc/self").map_or(u32::MAX, |m| m.uid())
    };
    // the gate's own account owns its operation store; root owns the switch, owners, zones, results
    let stdin = std::cell::RefCell::new(std::io::stdin());
    let op_place = site_operation_dispatch::OpPlace {
        store: std::path::Path::new(site_operation_dispatch::STORE),
        results: std::path::Path::new(site_operation_dispatch::RESULTS),
        etc: std::path::Path::new("/etc/ez2"),
        enabled: std::path::Path::new(site_operation_dispatch::ENABLED_FILE),
        root_uid: 0,
        store_uid: me,
        read_policy: aib_cloud_host::site_operation_proof::read_host_policy,
    };
    let root = gate::HostRoot::default();
    let at = gate::Place {
        root: &root,
        ops: Some((op_place, &site_operation_dispatch::HostWorker)),
        tables: std::path::Path::new("/etc/ez2/customers"),
        // root 0755, written by the root timers (6770f f4089b439a; 3e53b M1)
        state: std::path::Path::new("/var/lib/ez2-host-state"),
        rule: gate::TableRule::host(0),
        // only codes the signed sheet bound (3e53b): a first login binds nothing
        serials: gate::Serials::live(me),
        // IFACE-site-push r1: the package follows the command on the SSH channel; the stage is
        // the gate account's own (0700), root's v2 switch opens it
        push: Some(gate::Push {
            stage: site_push_stage::Stage {
                dir: std::path::Path::new(site_push_stage::STAGE),
                uid: me,
            },
            enabled: std::path::Path::new(site_push_stage::ENABLED_FILE),
            input: &stdin,
        }),
    };
    let (out, rc) = gate::serve(
        customer,
        role,
        command.as_deref(),
        cert.as_ref(),
        at,
        &gate::HostPct,
        &mut gate::journal,
    );
    print!("{out}");
    // root's fixed words for a line it answered itself; nothing when the answer is the refusal
    if !out.starts_with(gate::REFUSED) {
        eprint!("{}", root.words.borrow());
    }
    ExitCode::from(rc)
}

#[cfg(not(unix))]
fn main() -> ExitCode {
    eprintln!("ez2-host-gate runs on the Proxmox host (Linux) only");
    ExitCode::from(2)
}
