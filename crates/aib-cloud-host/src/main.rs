// SPDX-License-Identifier: Apache-2.0
//! `aib-cloud-host` — the host-side shell of Ez2 Managed Cloud (4.4.1 §12, I/O half).
//!
//! ```text
//! aib-cloud-host probe run   <plan.json> --host <public ip> [--out report.json] [--external]
//! aib-cloud-host probe merge <report.json> <report.json>… --out merged.json
//! aib-cloud-host probe one   <tcp|dns|icmp> <ip> <port>      (internal: runs inside a CT netns)
//! aib-cloud-host probe netns                                  (internal: prints the netns inode)
//! aib-cloud-host site verify [<code>] [--records dir] [--thin vg/pool] [--json]
//! aib-cloud-host site scan <domain> [--records dir] [--opened dir]   (official checksums, runnable / dot files under uploads, PHP changed in 7 days, administrators against the opening record; read-only, changes nothing)
//! aib-cloud-host site copy-main <customer> <test code> --main <main code> --plan [--list <file>]   (the main site onto its test site: reads both, changes nothing, prints the plan; 0 / 30 a check / 3 unread / 2 use)
//! aib-cloud-host site quarantine <code> --reason <r> --plan   (also: unquarantine, quarantine-archive; plan only)
//! aib-cloud-host site create <domain> --plan [--blank] [--tenant <id>]   (numbers, title, first administrators, the customer's quota and the ten steps of opening a site; plan only)
//! aib-cloud-host site create <domain> --apply <plan.json> [--tenant <id>]   (B1: recompute the plan under the host lock, same hash, then the clone only; undone on failure)
//! aib-cloud-host site create <domain> --run <code>   (a customer's opening in the background: their plan applied under their code, then --continue to the end; started by their `site create`)
//! aib-cloud-host site create <domain> --continue <code>   (B2: limits and network, firewall file, start; B3: install with the scheduler on a timer, identity — undone on failure; B4: licences, entry, health, then the full record; B5: the DNS records at Cloudflare between licences and entry — kept for a person on failure; from the opening record; each checked)
//! aib-cloud-host site login-link <domain> [--login <user>]   (a one-time link that logs an administrator straight in: the link on standard output only, the site keeps only its hash for 600 s)
//! aib-cloud-host site scheduler <code> --check | --plan | --apply [--records dir]   (E10 6.2: the site software's scheduler off and the five-minute timer in its place, for a site opened before the install did it; --check / --plan read only and also show the due events by hook, the automatic update settings and the queue; --apply writes only when every part was read and something needs putting right, as an operation)
//! aib-cloud-host site create <domain> --abandon <code> --plan | --apply <plan.json>   (an opening that stopped half way, never a site: container, firewall file, its marked DNS records, its passwords on the host, then the record to sites-creating/abandoned; numbers and code never given again; each step written, a new plan carries on)
//! aib-cloud-host site remove <code> --address <main address> --plan [--licences-left-at-vendor]   (probes the ten steps of a removal)
//! aib-cloud-host site remove <code> --address <main address> --apply <plan.json>   (carries it out up to the DNS step; approved operations only)
//! aib-cloud-host site restore-wpress <code> --plan --from <backup id> | --plan --close resolved|abandoned | --apply | --continue | --resolved | --abandon <plan.json>   (a customer's WordPress backup into one of their sites, step by step; a person closes one that cannot go on; the steps are not wired yet: B3 slices 3–4)
//! aib-cloud-host backup check [--remote <name>:<path>] [--records dir] [--json]   (lists the off-site backup; reads nothing else)
//! aib-cloud-host restore expect <file.wpress>   (what a customer's backup says the restored site must hold; reads one file)
//! aib-cloud-host restore verify <code> <file.wpress> [--users-extra N]   (after the import: the site's own counts against the backup's; read-only)
//! aib-cloud-host backup fresh <code> [--max-minutes N]   (a finished local dump of the site within N minutes, before an update; read-only)
//! aib-cloud-host edge domain preflight <name> --ip <ipv4> | edge domain add|rm <site> <name> --plan   (DNS lookups; plan only)
//! aib-cloud-host edge cf-only --plan | --check [--builtin] [--accept-diff] [--fw <file>]   (E6 H8: the edge's firewall file with 80 / 443 only from Cloudflare's checked list, and its read-back with the cards and the cluster switch; writes nothing; plan A leaves it off on purpose, its non-zero check is expected)
//! aib-cloud-host customer --site <code> | --tenant <id> --roles <r,…>          (forced command of a customer key; request in SSH_ORIGINAL_COMMAND)
//! aib-cloud-host card-call   (internal: root's look at one line of a host card, through sudo from the gate's account; two lines on standard input, no arguments)
//! aib-cloud-host card-check --all   (whether every card the gate has bound would come in by root's own files; read-only)
//! aib-cloud-host card-register --cert <file> --customer <c> --member <m> --owner <base64 point> --end <unix> [--computer c-…] [--apply]   (a host card, all five parts or none; without --apply only looked at; approved sheets only)
//! aib-cloud-host card-register … --check [--expect-tenant <t>]   (read-only: `fact <name> <value>` lines for program, tenant, card, computers, cards, owners, binding, ca, stopped, then the PLAN line or the refusal; never with --apply)
//! aib-cloud-host card-unregister --serial <16 hex> --expect-card-sha <64 hex> [--apply]   (a registered card's file, then its computer's, out again if still as registered; owners, binding and ca.pub kept; under the host lock)
//! aib-cloud-host card-bind add|remove <serial> <key>   (internal: run by card-register as the gate's account)
//! aib-cloud-host sudoers-show [--user <name>]   (what sudo reads for the gate's account: include, name, rule and nsswitch lines; read-only)
//! aib-cloud-host site usage [--sample-seconds N] [--json]   (what each site really uses and what ARC advises; read-only)
//! aib-cloud-host op status [<op id>] | op unfinished <target> | op recovered <op id> | op archive <op id> [--target <t>]   (journals and the host lock; recovered closes a checked operation; archive moves a finished journal aside, or a damaged one once the person names its target)
//! aib-cloud-host op stop <op id> --plan | op stop <op id> --apply <plan.json>   (E11: a stuck operation's own processes, by pid and start time; --apply only from an approved sign sheet: SIGTERM, then SIGKILL, then `failed stopped_at_<step>`)
//! aib-cloud-host roster check <file> | entry-lines <file> | ssh-lines <file> <site> | sudoers <file>… | share-check <file> [--owner a]… [--sharer a]   (a customer's roster as authorized_keys lines, or every roster as the entry account's sudoers file; prints, changes nothing)
//! aib-cloud-host site brand-check <code> [--records dir] [--json]   (a hidden site's brand scan: B1 B2 B3 B10 read so far, the rest named as not read; read-only)
//! aib-cloud-host site mask <code> --plan [--records dir]   (what one site CT still needs for the mask; read-only)
//! aib-cloud-host site leakcheck <code> --out <file> [--records dir]   (E6: the inside checklist as the site's own user, judged pass / leak / unread; answers only into the 0600 file, counts on standard output; read-only)
//! aib-cloud-host site dns --adopt <code> --plan|--apply|--check [--records dir]   (E6 S12: a hand-opened site's A records to this host made proxied and marked; plan / check read-only; the plan stops with 2 unless SSL is full/strict and the Edge's challenge passes the proxy)
//! aib-cloud-host ct mask                         (lxc.hook.mount of a site CT: covers what it would read of the machine underneath)
//! aib-cloud-host leak-words --out <file>   (the host's own part of the private leak list, read on the spot; values only into the 0600 file)
//! aib-cloud-host root-password apply <file>
//! aib-cloud-host spec lint <file> | spec plan <file> [--from <step>] [--json]   (provisioning spec; reads one file)
//! aib-cloud-host self-update <version> [--dest f] [--allow-downgrade] [--base-url file:///d]
//! aib-cloud-host --version                                    (aib-cloud-host <version> <os>-<arch>)
//! aib-cloud-host build-info     (aib-build-info version=<v> commit=<40 hex|unknown> dirty=<0|1>;)
//! ```
//!
//! `plan.json` is `aib_cloud::isolation::probe_plan()`; the report is what
//! `aib_cloud::isolation::judge()` accepts. The plan is validated as a whole before anything
//! runs; `from = ct:<id>` cells are executed by re-running this same binary under
//! `nsenter -t <init pid> -n` after proving the namespace it lands in is that container's.

// This binary runs on the Proxmox host (Linux) only: nsenter / lxc-info / pct, process groups,
// unix file modes. On any other OS it compiles to a stub that says so (f1fae 11-10: decide once
// at crate level instead of sprinkling #[cfg(unix)]), so the workspace still builds everywhere.
#[cfg(unix)]
mod backupcmd;
#[cfg(unix)]
mod brandcheckcmd;
#[cfg(unix)]
mod cachecmd;
// root's look at every line of a host card
#[cfg(unix)]
mod cardcall;
#[cfg(unix)]
mod cardcheck;
#[cfg(unix)]
mod cardentry;
// registering a card in one go, and a computer's end
#[cfg(unix)]
#[allow(dead_code)]
mod cards;
#[cfg(unix)]
#[allow(dead_code)]
mod cardwrite;
// card-register --check and card-unregister: what a card sheet did in bash (12-12)
#[cfg(unix)]
mod cardregcheck;
#[cfg(unix)]
mod cardunregister;
#[cfg(unix)]
mod cfdns;
#[cfg(unix)]
mod customercmd;
#[cfg(unix)]
mod dns_check;
#[cfg(unix)]
mod edgecmd;
#[cfg(unix)]
mod errorscmd;
#[cfg(unix)]
mod factscmd;
#[cfg(unix)]
mod hostneutral;
#[cfg(unix)]
mod hostread;
#[cfg(unix)]
mod leakcheckcmd;
#[cfg(unix)]
mod leakwordscmd;
#[cfg(unix)]
mod logingatereport;
#[cfg(unix)]
mod loginlink;
#[cfg(unix)]
mod maskcheck;
#[cfg(unix)]
mod maskcmd;
#[cfg(unix)]
mod netisolate;
#[cfg(unix)]
mod noticecmd;
#[cfg(unix)]
mod opstop;
#[cfg(unix)]
mod opstore;
#[cfg(unix)]
mod probe;
#[cfg(unix)]
mod quarantinecmd;
#[cfg(unix)]
mod restorecmd;
#[cfg(unix)]
mod restorestepscmd;
#[cfg(unix)]
mod rostercmd;
#[cfg(unix)]
#[allow(dead_code)]
mod signedplan;
#[cfg(unix)]
mod siteinfocmd;
// its first users, the key and the login, come next
#[cfg(unix)]
#[allow(dead_code)]
mod signedrun;
#[cfg(unix)]
mod siteabandon;
#[cfg(unix)]
mod sitecreatecmd;
#[cfg(unix)]
mod sitecreaterun;
// the gate's table reader and plan store, read by the root worker (site-op-run)
#[cfg(unix)]
#[allow(dead_code)]
mod gate;
// 6c, the part both ways share: used by go-live once Andy has chosen A or B
#[cfg(unix)]
mod owndomain_entry;
// the entry's health exception: its host policy and folder (ebab8 13:14 乙)
#[cfg(unix)]
mod healthpolicy;
#[cfg(unix)]
mod site_archive;
#[cfg(unix)]
#[allow(dead_code)]
mod site_operation_dispatch;
#[cfg(unix)]
mod site_operation_worker;
// the gate's push stage (IFACE-site-push r1): site-push-put lands here; the gate's route and the
// worker's reading come next
#[cfg(unix)]
#[allow(dead_code)]
mod site_push_plan;
// the code of a site's plugins and themes, for the AI on the owner's computer
#[cfg(unix)]
mod site_code;
#[cfg(unix)]
mod site_code_pick;
// taking a stage push back: what the push keeps for it, the files judged, push-recheck
#[cfg(unix)]
mod site_push_back;
// the host side of the stage push worker: each container step as the site's own user
#[cfg(unix)]
#[allow(dead_code)]
mod site_push_host;
// root's worker for a stage push (DESIGN-site-push-worker r0 + afb95 review): checks and the
// order of the steps
#[cfg(unix)]
#[allow(dead_code)]
mod site_push_run;
#[cfg(unix)]
#[allow(dead_code)]
mod site_push_stage;
// the package as root reads it before the worker writes a byte of it
#[cfg(unix)]
#[allow(dead_code)]
mod site_push_tar;
#[cfg(unix)]
mod site_remove_op;
#[cfg(unix)]
mod sitednscmd;
// own_host_key / ensure_own are for `site ssh-login` (aeb5c), which is not here yet; recorded / own
// are ssh people's (r21d), one file since the next-r21d merge
#[cfg(unix)]
#[allow(dead_code)]
mod sitehostkey;
#[cfg(unix)]
mod siteidentity;
#[cfg(unix)]
mod sitelive;
#[cfg(unix)]
mod sitemaskcmd;
#[cfg(unix)]
mod siteremovecmd;
#[cfg(unix)]
mod siteremovelic;
#[cfg(unix)]
mod sitescancmd;
// `site copy-main`: the main site onto its test site, the plan (DESIGN-ez2pm-site-copy-rust r2, slice 2)
#[cfg(unix)]
mod sitecopycmd;
#[cfg(unix)]
mod sitescheduler;
#[cfg(unix)]
mod siteusercron;
#[cfg(unix)]
mod siteverify;
#[cfg(unix)]
mod speccmd;
#[cfg(unix)]
mod sshkeycmd;
#[cfg(unix)]
#[allow(dead_code)]
mod sshkeywrite;
#[cfg(unix)]
mod sshpeople;
#[cfg(unix)]
mod sshpeoplelog;
#[cfg(unix)]
mod sshpeopleread;
#[cfg(unix)]
mod sudoersshow;
// the host program swapped in by the new build itself, for a thin swap sheet (12-12 丙)
#[cfg(unix)]
mod hostswap;
// P2a-2 / P2b: the real host behind SshHost; the `site ssh-key` command line calls it next
#[cfg(unix)]
mod sshkeyhost;
// pv21 §5d: the ssh-key operations not finished
#[cfg(unix)]
#[allow(dead_code)]
mod revokedkeys;
#[cfg(unix)]
mod sshkeyopen;
// the jump files' own lock
#[cfg(unix)]
mod jumpfile;
// stopping a customer's key at the entry
#[cfg(unix)]
#[allow(dead_code)]
mod stopentry;
// the entry's key file under a lock of its own
#[cfg(unix)]
#[allow(dead_code)]
mod entryfile;
#[cfg(unix)]
#[allow(dead_code)]
mod stopcard;
#[cfg(unix)]
#[allow(dead_code)]
mod stopclean;
#[cfg(unix)]
#[allow(dead_code)]
mod stopcmd;
#[cfg(unix)]
mod stopexpiry;
#[cfg(unix)]
#[allow(dead_code)]
mod stopkeys;
#[cfg(unix)]
#[allow(dead_code)]
mod stopline;
#[cfg(unix)]
#[allow(dead_code)]
mod stoplist;
#[cfg(unix)]
#[allow(dead_code)]
mod stopmarks;
#[cfg(unix)]
#[allow(dead_code)]
mod stopowed;
#[cfg(unix)]
#[allow(dead_code)]
mod stopwhom;
#[cfg(unix)]
mod update;
#[cfg(unix)]
mod usagecmd;
#[cfg(unix)]
mod worker_err;

use std::process::ExitCode;

#[cfg(unix)]
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match probe::main(&args) {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("aib-cloud-host: {e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(not(unix))]
fn main() -> ExitCode {
    eprintln!("aib-cloud-host runs on the Proxmox host (Linux) only; nothing to do on this OS");
    ExitCode::from(2)
}
