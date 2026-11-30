//! `ez2-host-gate --customer <c> --role <r>`: the forced command of the Ez2 host account (see
//! [`gate`]). Reads `SSH_ORIGINAL_COMMAND`, the customer's root-owned table under
//! `/etc/ez2/customers`, answers on stdout, exit 0 / 2.

use std::process::ExitCode;

#[cfg(unix)]
mod gate;

#[cfg(unix)]
fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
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
    let at = gate::Place {
        tables: std::path::Path::new("/etc/ez2/customers"),
        rule: gate::TableRule { owner_uid: 0 },
        serials: gate::Serials {
            dir: std::path::Path::new("/var/lib/ez2-host-gate/serials"),
            owner_uid: me,
            // only codes the signed sheet bound (3e53b): a first login binds nothing
            bind_new: false,
        },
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
    ExitCode::from(rc)
}

#[cfg(not(unix))]
fn main() -> ExitCode {
    eprintln!("ez2-host-gate runs on the Proxmox host (Linux) only");
    ExitCode::from(2)
}
