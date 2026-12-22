// SPDX-License-Identifier: Apache-2.0
//! `aib-support`: the problem report ([`aib_support::cli`]) without aibd's help.

fn main() -> std::process::ExitCode {
    let beside = std::env::current_exe()
        .ok()
        .and_then(|exe| aib_support::gather::aibd_beside(&exe));
    aib_support::cli::run(std::env::args_os().skip(1), beside, None).into()
}
