//! aib-askpass: the passphrase of a customer's sealed Ez2 host key, for ssh and ssh-keygen
//! (`SSH_ASKPASS`, `SSH_ASKPASS_REQUIRE=force`; PLAN-onekey-per-customer §3). It opens only the
//! seal of a key under aibd's own `trusted` folder of the shape `ez2host-<customer>_ed25519`
//! ([`aibd::sealed_key::seal_for`]); anything else, or a seal that does not open, prints nothing
//! and exits 1.

use std::io::Write;
use std::process::ExitCode;

fn main() -> ExitCode {
    let data = std::env::var_os("AIBD_DATA_DIR")
        .map(std::path::PathBuf::from)
        .or_else(aibd::platform::default_data_dir);
    let prompt = std::env::args().nth(1);
    let env_seal = std::env::var(aibd::sealed_key::SEAL_ENV).ok();
    let sealer = aibd::sealed_key::this_sealer();
    let Some(out) = aibd::sealed_key::askpass_main(data, prompt, env_seal, sealer.as_ref()) else {
        return ExitCode::from(1);
    };
    let mut o = std::io::stdout().lock();
    if o.write_all(&out).and_then(|()| o.flush()).is_err() {
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}
