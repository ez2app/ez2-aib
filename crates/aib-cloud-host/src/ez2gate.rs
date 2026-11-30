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
        let _ = gate::syslog("action=refused bad_arguments");
        println!("{}", gate::REFUSED);
        return ExitCode::from(2);
    };
    let command = std::env::var("SSH_ORIGINAL_COMMAND").ok();
    // sshd ExposeAuthInfo: the certificate's key id and serial for the audit line (M1)
    let cert = std::env::var_os("SSH_USER_AUTH")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| gate::cert_id(&t));
    let (out, rc) = gate::serve(
        customer,
        role,
        command.as_deref(),
        cert.as_ref(),
        std::path::Path::new("/etc/ez2/customers"),
        gate::TableRule { owner_uid: 0 },
        &gate::HostPct,
        &mut gate::syslog,
    );
    print!("{out}");
    ExitCode::from(rc)
}

#[cfg(not(unix))]
fn main() -> ExitCode {
    eprintln!("ez2-host-gate runs on the Proxmox host (Linux) only");
    ExitCode::from(2)
}
