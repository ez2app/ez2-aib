//! `ez2-host-gate`: the only program the Ez2 host account (`ez2host`) may run (DESIGN-ez2-host-serial-
//! mvp-c2f0b-1130 r1.1 §1; 3e53b M1–M3, N1–N5; Andy 11-30 14:1x「不是 root、只看得到自己買的套組、
//! 別人連存在都不能推測」).
//!
//! sshd runs it as the forced command of one line of the separate sshd's principal file:
//! `command="ez2-host-gate --customer <c> --role <r>",… ez2:<c>:<r>` ⇒ the customer and the role come
//! from the host's own file, never from the client; the client gives only `SSH_ORIGINAL_COMMAND`.
//!
//! - The customer's containers come from a root-owned table (`<dir>/<customer>.list`, one
//!   `ct <code> <vmid> <site> <domain>` per line; DESIGN-ez2host-batch1-shapes-6770f-1130 §1): a
//!   code is 8 random base32 letters, never the vmid (N1 / M7); the site code is `s-` and 6 of
//!   a–z 0–9 or `site` and 1–3 digits (the two forms the host's site records have); the main domain
//!   is lowercase LDH, dotted, its last label with a letter (never an IP's shape; 3e53b L1), at
//!   most [`DOMAIN_MAX`] 47 (so a `disk <domain> …` line fits aibd's 80). Code, vmid,
//!   site code and domain are each at most once in all the tables. The old three-word line is
//!   refused like any bad line (one shape only: the sheet checks the new tables with
//!   `--check-tables --dir` before the gate is swapped). A table missing, not a plain file, not
//!   root-owned, writable by anyone else, or with one line not of these shapes ⇒ everything is
//!   refused (90856 13). One `plan <bytes>` line may say what the customer bought (all their
//!   containers together; ebab8 11-30 甲, Andy 16:1x: a cap shared, not a reservation), one
//!   `term <YYYY-MM-DD>` until when (Andy 11-30 23:0x); a second one, bytes not plain digits above
//!   0, or not a real date, refuses everything too.
//! - Actions (read-only, every known role): `status`, `ct-status <code>`, `disk` (by code, as
//!   before); and by main domain only, sorted by it, no code / vmid / site code (DECISION-council-
//!   ez2scope r1 §3 F2 / F3 / F6a, §10): `sites` (`site <domain> <state>`), `usage` (`disk` /
//!   `mem` / `cpu` lines per site), `backup` (`backup <domain> <date|none|unknown>`, from the
//!   root-written state file), `plan` (`plan <bytes|none>` / `term <date|none>` / `sites <n>`).
//!   `unknown` = not read, never 0; `none` = the table or the file says there is none (the card
//!   then says not given, it never guesses). Anything else
//!   — another word, one more argument, a second space, a code not in this customer's table, a code
//!   of another customer, a code that does not exist — is the same one line `gate_refused`, exit 2,
//!   decided from the table before any container is asked (N3 / M8: no "found it, then refused").
//! - Every answer lists only this customer's codes or domains; no vmid, no count of anything else,
//!   no host total (N2 / M9).
//! - The container calls go through [`Pct`], so the same rules are tested with a fake (N5).

use std::path::Path;

/// The one refusal, whatever the reason (M8).
pub const REFUSED: &str = "gate_refused";

/// The Ez2.PAGE roles (ez2-ai shared/ez2-page-tenant-authorization.js; ebab8 11-30 14:10).
pub const ROLES: [&str; 6] = ["owner", "admin", "editor", "publisher", "analyst", "viewer"];

/// What a container answers, asked by vmid.
pub trait Pct {
    /// `running` / `stopped` / … as the host says it.
    fn status(&self, vmid: u32) -> Result<String, ()>;
    /// The container's own root disk: (used bytes, size bytes).
    fn disk(&self, vmid: u32) -> Result<(u64, u64), ()>;
    /// Memory and CPU of each container, as their cgroups say, in the same order; every part
    /// `None` when not read. All asked together: the CPU is two reads a second apart.
    fn usage(&self, vmids: &[u32]) -> Vec<Use>;
}

/// One container's memory and CPU (DECISION-council-ez2scope F3): `None` = not read, never 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Use {
    /// bytes in use
    pub mem: Option<u64>,
    /// the limit: `Some(None)` = no limit (`max`)
    pub mem_max: Option<Option<u64>>,
    /// CPU used over the last second, in thousandths of one core
    pub cpu: Option<u64>,
    /// the CPU limit in thousandths of one core: `Some(None)` = no limit
    pub cpu_max: Option<Option<u64>>,
}

/// Whether a row's domain is served: an owner's own domain is `Waiting` for its DNS until
/// it goes live, `Lost` once another tenant proved it first (3e53b M1; left for a person).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mark {
    #[default]
    Live,
    Waiting,
    Lost,
}

impl Mark {
    // the root worker writes rows; the gate only reads them
    #[allow(dead_code)]
    fn word(self) -> &'static str {
        match self {
            Mark::Live => "",
            Mark::Waiting => " waiting",
            Mark::Lost => " lost",
        }
    }
}

/// One container of a customer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ct {
    pub code: String,
    pub vmid: u32,
    /// the host's site code (`s-…` / `site…`): never in an answer
    pub site: String,
    /// the site's main domain: what the customer sees and names
    pub domain: String,
    /// an own domain not live yet (a sixth word on the line); every other row is `Live`
    pub mark: Mark,
}

impl Ct {
    // the root worker writes rows; the gate only reads them
    #[allow(dead_code)]
    /// The row's line in the table, as written and as matched exactly.
    pub fn line(&self) -> String {
        format!(
            "ct {} {} {} {}{}",
            self.code,
            self.vmid,
            self.site,
            self.domain,
            self.mark.word()
        )
    }
}

/// What the table says the customer bought (`None` = the table has no such line).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Plan {
    pub bytes: Option<u64>,
    /// `(year, month, day)`
    pub term: Option<(u16, u8, u8)>,
    pub name: Option<String>,
    pub mem: Option<u64>,
    pub cpu: Option<u64>,
}

/// Who may own the table and how it may be read.
#[derive(Debug, Clone, Copy)]
pub struct TableRule {
    pub owner_uid: u32,
    /// How a root-owned host policy file is read (`site-ops-zones`): on the host
    /// [`aib_cloud_host::site_operation_proof::read_host_policy`] (every folder up to `/`
    /// checked); tests hand in a reader for a scratch folder (3e53b REVIEW-D L2).
    pub read_policy: fn(&Path, u32, usize) -> Option<String>,
}

impl TableRule {
    /// The host's rule: tables owned by `owner_uid`, policies read the trusted way.
    pub fn host(owner_uid: u32) -> Self {
        TableRule {
            owner_uid,
            read_policy: aib_cloud_host::site_operation_proof::read_host_policy,
        }
    }
}

pub(crate) fn name_ok(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
}

/// A container code: 8 lowercase base32 letters (a–z, 2–7).
pub fn code_ok(s: &str) -> bool {
    s.len() == 8
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || (b'2'..=b'7').contains(&b))
}

/// A site code: `s-` and 6 of a–z 0–9, or `site` and 1–3 digits (the host's two forms).
pub fn site_ok(s: &str) -> bool {
    if let Some(r) = s.strip_prefix("s-") {
        return r.len() == 6
            && r.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    }
    s.strip_prefix("site")
        .is_some_and(|r| (1..=3).contains(&r.len()) && r.bytes().all(|b| b.is_ascii_digit()))
}

/// The longest main domain: `disk <domain> <used> <size>` with 13-digit numbers (up to 9 TB) stays
/// within the 80 aibd keeps of a line.
pub const DOMAIN_MAX: usize = 47;

/// A main domain: lowercase, at least two labels of a–z 0–9 `-` (not first or last), at most
/// [`DOMAIN_MAX`] in all so one answer line stays within aibd's 80 (an IDN as its `xn--` form).
pub fn domain_ok(s: &str) -> bool {
    let labels: Vec<&str> = s.split('.').collect();
    s.len() <= DOMAIN_MAX
        && labels.len() >= 2
        && labels
            .last()
            .is_some_and(|t| t.bytes().any(|b| b.is_ascii_lowercase()))
        && labels.iter().all(|l| {
            !l.is_empty()
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes()
                    .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
        })
}

/// `term <YYYY-MM-DD>`: a real date.
fn term_date(s: &str) -> Option<(u16, u8, u8)> {
    let b = s.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r].iter().all(u8::is_ascii_digit);
    if b.len() != 10
        || b[4] != b'-'
        || b[7] != b'-'
        || !digits(0..4)
        || !digits(5..7)
        || !digits(8..10)
    {
        return None;
    }
    let y: u16 = s[0..4].parse().ok()?;
    let m: u8 = s[5..7].parse().ok()?;
    let d: u8 = s[8..10].parse().ok()?;
    let leap = (y.is_multiple_of(4) && !y.is_multiple_of(100)) || y.is_multiple_of(400);
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    (y >= 2000 && (1..=days).contains(&d)).then_some((y, m, d))
}

/// The customer's table, or `None` (refuse everything).
pub fn read_table(dir: &Path, customer: &str, rule: TableRule) -> Option<Vec<Ct>> {
    read_table_plan(dir, customer, rule).map(|(cts, _)| cts)
}

/// `plan <bytes>`: plain digits (no sign, no space), above 0.
fn plan_bytes(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|v| *v > 0)
}

/// `name <plan-name>`: non-empty single token without whitespace or control chars, and not `"none"`.
fn plan_name(s: &str) -> Option<String> {
    (!s.is_empty()
        && s.len() <= 64
        && s != "none"
        && !s.chars().any(|c| c.is_control() || c.is_whitespace()))
    .then(|| s.to_owned())
}

/// The customer's table and the plan it names, or `None` (refuse everything).
fn read_table_plan(dir: &Path, customer: &str, rule: TableRule) -> Option<(Vec<Ct>, Plan)> {
    use std::os::unix::fs::MetadataExt;
    if !name_ok(customer) {
        return None;
    }
    // one rule for the folder above, the folder and the file: the right kind, root's, nobody
    // else may write; read without following a link
    let kept = |m: &std::fs::Metadata, want_dir: bool| {
        let kind_ok = if want_dir {
            m.file_type().is_dir()
        } else {
            m.file_type().is_file()
        };
        kind_ok && m.uid() == rule.owner_uid && m.mode() & 0o022 == 0
    };
    let safe_dir = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| kept(&m, true));
    let path = dir.join(format!("{customer}.list"));
    // L1 (3e53b): the folder above (/etc/ez2) is checked too
    let parent_ok = dir.parent().is_some_and(safe_dir);
    if !parent_ok || !safe_dir(dir) {
        return None;
    }
    // L2 (3e53b): the name is checked without following a link, then the file read is the one
    // checked (same device and inode, read through the opened handle)
    let before = std::fs::symlink_metadata(&path).ok()?;
    if !kept(&before, false) {
        return None;
    }
    let mut f = std::fs::File::open(&path).ok()?;
    let now = f.metadata().ok()?;
    if now.dev() != before.dev() || now.ino() != before.ino() {
        return None;
    }
    let mut text = String::new();
    std::io::Read::read_to_string(&mut f, &mut text).ok()?;
    let mut out: Vec<Ct> = Vec::new();
    let mut plan = Plan::default();
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split(' ').collect();
        if let ["plan", bytes] = f.as_slice() {
            if plan.bytes.is_some() {
                return None;
            }
            plan.bytes = Some(plan_bytes(bytes)?);
            continue;
        }
        if let ["term", date] = f.as_slice() {
            if plan.term.is_some() {
                return None;
            }
            plan.term = Some(term_date(date)?);
            continue;
        }
        if let ["name", name] = f.as_slice() {
            if plan.name.is_some() {
                return None;
            }
            plan.name = Some(plan_name(name)?);
            continue;
        }
        if let ["mem", bytes] = f.as_slice() {
            if plan.mem.is_some() {
                return None;
            }
            plan.mem = Some(plan_bytes(bytes)?);
            continue;
        }
        if let ["cpu", millicores] = f.as_slice() {
            if plan.cpu.is_some() {
                return None;
            }
            plan.cpu = Some(plan_bytes(millicores)?);
            continue;
        }
        let (code, vmid, site, domain, mark) = match f.as_slice() {
            ["ct", code, vmid, site, domain] => (code, vmid, site, domain, Mark::Live),
            ["ct", code, vmid, site, domain, "waiting"] => {
                (code, vmid, site, domain, Mark::Waiting)
            }
            ["ct", code, vmid, site, domain, "lost"] => (code, vmid, site, domain, Mark::Lost),
            _ => return None,
        };
        let vmid: u32 = vmid.parse().ok().filter(|v| *v > 0)?;
        let ct = Ct {
            code: (*code).to_owned(),
            vmid,
            site: (*site).to_owned(),
            domain: (*domain).to_owned(),
            mark,
        };
        // within one table a domain is listed once, whatever its mark
        if !code_ok(code)
            || !site_ok(site)
            || !domain_ok(domain)
            || out.iter().any(|c| shares(c, &ct) || c.domain == ct.domain)
        {
            return None;
        }
        out.push(ct);
    }
    out.sort_by(|a, b| a.code.cmp(&b.code));
    Some((out, plan))
}

/// Two lines naming the same container, code, site or live domain. 3e53b M1: an own
/// domain only waited on (or lost) holds nothing across tenants, so two tenants may each
/// wait on one name; the first to prove it goes live (`site-domains`, written once).
fn shares(a: &Ct, b: &Ct) -> bool {
    a.vmid == b.vmid
        || a.code == b.code
        || a.site == b.site
        || (a.domain == b.domain && a.mark == Mark::Live && b.mark == Mark::Live)
}

/// The customer's table checked against every other table in the folder (3e53b M2, 90856): a vmid,
/// a code, a site code or a main domain of this customer found in another customer's table, or
/// another table not kept safe /
/// not readable, ⇒ `None` (refuse everything; a wrong setup refuses, never shares). The same work
/// is done whatever is asked, so the answer says nothing of the other tables.
pub fn own_table(dir: &Path, customer: &str, rule: TableRule) -> Option<(Vec<Ct>, Plan)> {
    let (mine, plan) = read_table_plan(dir, customer, rule)?;
    for e in std::fs::read_dir(dir).ok()? {
        let name = e.ok()?.file_name();
        let name = name.to_str()?;
        let Some(other) = name.strip_suffix(".list") else {
            continue;
        };
        if other == customer {
            continue;
        }
        let theirs = read_table(dir, other, rule)?;
        if theirs.iter().any(|t| mine.iter().any(|m| shares(m, t))) {
            return None;
        }
    }
    Some((mine, plan))
}

/// The asked action, parsed against this customer's own codes only.
#[derive(Debug, PartialEq, Eq)]
enum Action<'a> {
    Status,
    Disk,
    CtStatus(&'a Ct),
    Sites,
    SiteOpsTargets,
    SiteOpsZones,
    Usage,
    Backup,
    Plan,
    Site(&'a Ct),
}

fn parse<'a>(command: &str, mine: &'a [Ct]) -> Option<Action<'a>> {
    let words: Vec<&str> = command.split(' ').collect();
    match words.as_slice() {
        ["status"] => Some(Action::Status),
        ["disk"] => Some(Action::Disk),
        ["sites"] => Some(Action::Sites),
        ["site-ops-targets"] => Some(Action::SiteOpsTargets),
        ["site-ops-zones"] => Some(Action::SiteOpsZones),
        ["usage"] => Some(Action::Usage),
        ["backup"] => Some(Action::Backup),
        ["plan"] => Some(Action::Plan),
        ["site", domain] => mine.iter().find(|c| c.domain == *domain).map(Action::Site),
        ["ct-status", code] => mine.iter().find(|c| c.code == *code).map(Action::CtStatus),
        _ => None,
    }
}

fn word(s: &str) -> String {
    let w: String = s
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(16)
        .collect();
    if w.is_empty() {
        "unknown".into()
    } else {
        w
    }
}

/// Root's markers of archived sites, beside the tables' folder (`/etc/ez2/site-archived/<code>`,
/// one line `archived`): the worker writes one when an archive is read back.
pub const ARCHIVED_DIR: &str = "site-archived";

#[cfg(test)]
/// One run: `(stdout, exit code)`. `command` is `SSH_ORIGINAL_COMMAND` (`None` = a login with no
/// command: refused, there is no shell).
pub fn run(
    customer: &str,
    role: &str,
    command: Option<&str>,
    table_dir: &Path,
    rule: TableRule,
    pct: &dyn Pct,
) -> (String, u8) {
    // the tests keep the state files beside the tables' folder
    let state = table_dir.parent().unwrap_or(table_dir);
    let (out, rc, _) = decide(customer, role, command, table_dir, state, rule, pct);
    (out, rc)
}

/// What one run did, for the audit line (M1): a closed action word, the container's code only,
/// the length of what the client sent (never its text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Audit {
    pub action: &'static str,
    pub ct: Option<String>,
    pub cmd_len: usize,
}

fn decide(
    customer: &str,
    role: &str,
    command: Option<&str>,
    table_dir: &Path,
    state: &Path,
    rule: TableRule,
    pct: &dyn Pct,
) -> (String, u8, Audit) {
    let cmd_len = command.map_or(0, str::len);
    let refuse = || {
        (
            format!("{REFUSED}\n"),
            2u8,
            Audit {
                action: "refused",
                ct: None,
                cmd_len,
            },
        )
    };
    if !ROLES.contains(&role) {
        return refuse();
    }
    let Some((mine, plan)) = own_table(table_dir, customer, rule) else {
        return refuse();
    };
    let Some(action) = command.and_then(|c| parse(c, &mine)) else {
        return refuse();
    };
    if matches!(action, Action::SiteOpsTargets | Action::SiteOpsZones) && role != "owner" {
        return refuse();
    }
    let audit = Audit {
        action: match action {
            Action::Status => "status",
            Action::Disk => "disk",
            Action::CtStatus(_) => "ct-status",
            Action::Sites => "sites",
            Action::SiteOpsTargets => "site-ops-targets",
            Action::SiteOpsZones => "site-ops-zones",
            Action::Usage => "usage",
            Action::Backup => "backup",
            Action::Plan => "plan",
            Action::Site(_) => "site",
        },
        ct: match action {
            Action::CtStatus(c) | Action::Site(c) => Some(c.code.clone()),
            _ => None,
        },
        cmd_len,
    };
    let mut by_domain: Vec<&Ct> = mine.iter().collect();
    by_domain.sort_by(|a, b| a.domain.cmp(&b.domain));
    let mut out = String::new();
    match action {
        Action::Status => {
            for c in &mine {
                let s = pct.status(c.vmid).map(|s| word(&s));
                out.push_str(&format!(
                    "{} {}\n",
                    c.code,
                    s.unwrap_or_else(|()| "unknown".into())
                ));
            }
        }
        Action::CtStatus(c) => {
            let s = pct.status(c.vmid).map(|s| word(&s));
            out.push_str(&format!(
                "{} {}\n",
                c.code,
                s.unwrap_or_else(|()| "unknown".into())
            ));
        }
        Action::Disk => {
            for c in &mine {
                match pct.disk(c.vmid) {
                    Ok((used, size)) => out.push_str(&format!("{} {used} {size}\n", c.code)),
                    Err(()) => out.push_str(&format!("{} unknown\n", c.code)),
                }
            }
        }
        // F2: the main domain from the table, the state from the host; no vmid, no address
        Action::Sites => {
            for c in &by_domain {
                let s = pct
                    .status(c.vmid)
                    .map_or_else(|()| "unknown".into(), |s| word(&s));
                out.push_str(&format!("site {} {s}\n", c.domain));
            }
            // CONTRACT §43 (ebab8 22:08): the owner's archive button needs the public code and
            // whether the site is archived already (root's marker, written by site-op-run)
            if role == "owner" {
                let marks = table_dir.parent().map(|b| b.join(ARCHIVED_DIR));
                for c in &by_domain {
                    let archived = marks
                        .as_ref()
                        .and_then(|m| (rule.read_policy)(&m.join(&c.code), rule.owner_uid, 64))
                        .is_some_and(|t| t == "archived\n");
                    let can = if archived { "no" } else { "yes" };
                    out.push_str(&format!("archive {} {} {can}\n", c.domain, c.code));
                }
                // ebab8 05:36 B (fc7f9): the permanent-removal button's signal, archived sites
                // only: yes = root's marker says archived and the container is stopped now (the
                // gate's own reading; site-plan remove checks the marker again, the worker the rest)
                for c in &by_domain {
                    let archived = marks
                        .as_ref()
                        .and_then(|m| (rule.read_policy)(&m.join(&c.code), rule.owner_uid, 64))
                        .is_some_and(|t| t == "archived\n");
                    if archived {
                        let stopped = pct.status(c.vmid).is_ok_and(|s| word(&s) == "stopped");
                        let can = if stopped { "yes" } else { "no" };
                        out.push_str(&format!("remove {} {} {can}\n", c.domain, c.code));
                    }
                }
                // fc7f9 12:20 / ebab8 12:18 one: the go-live button's signal, only for an own
                // domain's site waiting for DNS (the only kind that can go live; and aibd keeps
                // the first 64 lines of an answer, fc7f9 12:39). Go-live is not open on this host
                // yet, so `no`; the commit that opens it (GOLIVE_OPEN) gives `yes` where
                // site-plan golive would plan, and the compile-time guard below stops it being
                // opened without that
                const _: () = assert!(!aib_cloud_host::site_operation_proof::GOLIVE_OPEN);
                for c in by_domain.iter().filter(|c| c.mark == Mark::Waiting) {
                    out.push_str(&format!("golive {} {} no\n", c.domain, c.code));
                }
                // ebab8 20:43 第 3 項: the host-information mask of each site, the owner's only
                // (a customer is not shown how the host is hidden from it); no vmid, no code
                let book = mask_book(
                    &state.join(aib_cloud::mask::BOOK_NAME),
                    rule,
                    std::time::SystemTime::now(),
                );
                for c in &by_domain {
                    out.push_str(&mask_line(&c.domain, c.vmid, book.as_ref()));
                }
            }
        }
        // Lifecycle planning uses the public code from the same tenant table as the gate.
        // This lookup grants no write access and does not need to contact a container.
        Action::SiteOpsTargets => {
            for c in &by_domain {
                out.push_str(&format!("site {} {}\n", c.code, c.domain));
            }
        }
        Action::SiteOpsZones => {
            use aib_cloud_host::site_operation_proof::parse_create_zone;
            let Some(policy_path) = table_dir
                .parent()
                .map(|base| base.join("site-create-zones").join(customer))
            else {
                return refuse();
            };
            let Some(policy) = (rule.read_policy)(&policy_path, rule.owner_uid, 254) else {
                return refuse();
            };
            let Some(zone) = parse_create_zone(&policy) else {
                return refuse();
            };
            out.push_str(&format!("zone {zone}\n"));
        }
        // F3: three lines a site; `unknown` = not read (never 0), `none` = no limit
        Action::Usage => {
            let vmids: Vec<u32> = by_domain.iter().map(|c| c.vmid).collect();
            let uses = pct.usage(&vmids);
            for (i, c) in by_domain.iter().enumerate() {
                use_lines(&mut out, c, uses.get(i).copied().unwrap_or_default(), pct);
            }
        }
        // F23–F25 (ebab8 23:27, 6770f): one site by its main domain: state, use, versions, backup
        // (the response and certificate are measured by aibd, where the customer is)
        Action::Site(c) => {
            let now = std::time::SystemTime::now();
            let st = pct
                .status(c.vmid)
                .map_or_else(|()| "unknown".into(), |s| word(&s));
            let d = &c.domain;
            out.push_str(&format!("site {d} {st}\n"));
            let u = pct.usage(&[c.vmid]).first().copied().unwrap_or_default();
            use_lines(&mut out, c, u, pct);
            let facts = facts_book(&state.join(FACTS_FILE), rule, now);
            let f = facts
                .as_ref()
                .and_then(|b| b.iter().find(|(v, _, _)| *v == c.vmid));
            let ver = |v: Option<&Option<String>>| {
                v.and_then(Option::as_deref).unwrap_or("unknown").to_owned()
            };
            out.push_str(&format!(
                "ver {} wp {} php {}\n",
                c.domain,
                ver(f.map(|x| &x.1)),
                ver(f.map(|x| &x.2))
            ));
            let book = backup_book(&state.join(BACKUP_FILE), rule, now);
            out.push_str(&format!(
                "backup {} {}\n",
                c.domain,
                backup_word(book.as_deref(), c.vmid)
            ));
        }
        // F6a: the day of the newest backup holding each site, from the root-written state file
        Action::Backup => {
            let book = backup_book(&state.join(BACKUP_FILE), rule, std::time::SystemTime::now());
            for c in &by_domain {
                let day = backup_word(book.as_deref(), c.vmid);
                out.push_str(&format!("backup {} {day}\n", c.domain));
            }
        }
        // Andy 11-30 23:0x: the plan tab, from the root-owned table only
        Action::Plan => {
            match plan.bytes {
                Some(p) => out.push_str(&format!("plan {p}\n")),
                None => out.push_str("plan none\n"),
            }
            match plan.term {
                Some(d) => out.push_str(&format!("term {}\n", day_word(d))),
                None => out.push_str("term none\n"),
            }
            out.push_str(&format!("sites {}\n", mine.len()));
            match &plan.name {
                Some(n) => out.push_str(&format!("name {n}\n")),
                None => out.push_str("name none\n"),
            }
            match plan.mem {
                Some(m) => out.push_str(&format!("mem {m}\n")),
                None => out.push_str("mem none\n"),
            }
            match plan.cpu {
                Some(c) => out.push_str(&format!("cpu {c}\n")),
                None => out.push_str("cpu none\n"),
            }
        }
    }
    (out, 0, audit)
}

/// What the gate takes from the certificate sshd accepted (`ExposeAuthInfo`, the file named by
/// `SSH_USER_AUTH`), never from the client: key id, serial, the customer's key and the CA that
/// signed it (3e53b r2 N7: which of the three exchangers).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cert {
    pub key_id: String,
    pub serial: u64,
    /// `SHA256:…` of the customer's public key in the certificate (what a serial is bound to)
    pub key_fp: String,
    /// `SHA256:…` of the signing CA, as `ssh-keygen -lf` prints it
    pub ca_fp: String,
    pub valid_after: u64,
    pub valid_before: u64,
    /// who it may come in as, and the signing key as a line of `ca.pub`: for registering a card;
    /// in the gate sshd has looked at both
    #[allow(dead_code)]
    pub principals: Vec<String>,
    #[allow(dead_code)]
    pub ca_line: String,
}

/// The certificate in sshd's auth-info text (`publickey ssh-ed25519-cert-v01@openssh.com <b64>`),
/// read field by field (PROTOCOL.certkeys); anything else ⇒ `None`.
pub fn cert_of(auth: &str) -> Option<Cert> {
    let b64 = auth.lines().find_map(|l| {
        let f: Vec<&str> = l.split(' ').collect();
        match f.as_slice() {
            ["publickey", "ssh-ed25519-cert-v01@openssh.com", b, ..] => Some(*b),
            _ => None,
        }
    })?;
    let blob = b64_decode(b64)?;
    let mut r = Wire(&blob);
    if r.string()? != b"ssh-ed25519-cert-v01@openssh.com" {
        return None;
    }
    r.string()?; // nonce
    let pk = r.string()?;
    if pk.len() != 32 {
        return None;
    }
    let serial = u64::from_be_bytes(r.take(8)?.try_into().ok()?);
    r.take(4)?; // type
    let id: String = std::str::from_utf8(r.string()?)
        .ok()?
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':'))
        .take(64)
        .collect();
    let mut names = Wire(r.string()?);
    let mut principals = Vec::new();
    while !names.0.is_empty() {
        principals.push(std::str::from_utf8(names.string()?).ok()?.to_owned());
    }
    let valid_after = u64::from_be_bytes(r.take(8)?.try_into().ok()?);
    let valid_before = u64::from_be_bytes(r.take(8)?.try_into().ok()?);
    r.string()?; // critical options
    r.string()?; // extensions
    r.string()?; // reserved
    let ca = r.string()?;
    let ca_type = std::str::from_utf8(Wire(ca).string()?).ok()?;
    let mut key = Vec::with_capacity(51);
    for part in [&b"ssh-ed25519"[..], pk] {
        key.extend_from_slice(&(part.len() as u32).to_be_bytes());
        key.extend_from_slice(part);
    }
    Some(Cert {
        key_id: id,
        serial,
        key_fp: fingerprint(&key),
        ca_fp: fingerprint(ca),
        valid_after,
        valid_before,
        principals,
        ca_line: format!("{ca_type} {}", b64_of(ca)),
    })
}

/// Base64 with its padding, as key files have it.
fn b64_of(bytes: &[u8]) -> String {
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Reads SSH wire fields front to back.
struct Wire<'a>(&'a [u8]);

impl<'a> Wire<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, rest) = (self.0.get(..n)?, self.0.get(n..)?);
        self.0 = rest;
        Some(head)
    }
    fn string(&mut self) -> Option<&'a [u8]> {
        let n = u32::from_be_bytes(self.take(4)?.try_into().ok()?) as usize;
        self.take(n)
    }
}

/// `SHA256:` + unpadded base64 of the key blob's sha256, the `ssh-keygen -lf` form.
pub fn fingerprint(blob: &[u8]) -> String {
    use sha2::Digest;
    let d = sha2::Sha256::digest(blob);
    let t = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::from("SHA256:");
    for ch in d.chunks(3) {
        let v = u32::from(ch[0]) << 16
            | u32::from(*ch.get(1).unwrap_or(&0)) << 8
            | u32::from(*ch.get(2).unwrap_or(&0));
        for i in 0..=ch.len() {
            o.push(t[(v >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    o
}

pub(crate) fn fp_ok(s: &str) -> bool {
    s.strip_prefix("SHA256:").is_some_and(|b| {
        b.len() == 43
            && b.bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/')
    })
}

pub(crate) fn b64_decode(s: &str) -> Option<Vec<u8>> {
    let mut v = 0u32;
    let mut n = 0u32;
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    for c in s.bytes() {
        let d = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        v = (v << 6) | u32::from(d);
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((v >> n) as u8);
        }
    }
    Some(out)
}

/// The serial's code in the key id `ez2s-<16 hex>-<…>` (the exchanger writes sha256(serial)'s first
/// 16 hex there; the serial itself never reaches the host).
pub fn serial_code(key_id: &str) -> Option<&str> {
    let rest = key_id.strip_prefix("ez2s-")?;
    let code = rest.get(..16)?;
    (hex_code(code) && rest.as_bytes().get(16) == Some(&b'-')).then_some(code)
}

/// A card's 16 lower hex.
pub(crate) fn hex_code(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Where the host keeps "serial code → the first customer key that logged in with it" (design
/// 3pass §2, D): one file per code under a folder only the gate's account may write (it runs
/// nothing but the gate).
#[derive(Clone, Copy)]
pub struct Serials<'a> {
    pub dir: &'a Path,
    pub owner_uid: u32,
    /// `false` (the host, 3e53b 主機套用單審稿): only a code the signed sheet
    /// bound beforehand lets anyone in; a first login binds nothing. `true` is the exchanger
    /// design's first-login binding, kept for later.
    pub bind_new: bool,
}

/// Where the installed gate keeps its serial book (the gate's own account, 0700).
pub const SERIALS_DIR: &str = "/var/lib/ez2-host-gate/serials";

/// The temporary name of one bind: pid, a count this process keeps (so two binds in one process
/// never share it, even on the same clock reading), the clock's nanoseconds.
fn tmp_name(nanos: u32) -> String {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!(".tmp-{}-{n}-{nanos}", std::process::id())
}

impl Serials<'static> {
    /// The installed gate's book (ez2-host-gate's entry): only codes a signed sheet bound
    /// beforehand let anyone in, a first login binds nothing (3e53b); a test holds it to that.
    pub fn live(owner_uid: u32) -> Self {
        Serials {
            dir: Path::new(SERIALS_DIR),
            owner_uid,
            bind_new: false, // live entry: a first login binds nothing
        }
    }
}

/// The longest certificate the gate takes: a year and the 5 minutes it starts back (3e53b: who
/// keeps a CA key could sign one for years). How long a computer comes in is root's `end`, at
/// most 90 days at a time ([`Root`] is asked for every line); this is only the outer bound.
pub const MAX_LIFE: u64 = 365 * 86_400 + 300;

/// What the host's book says about this serial and this key.
#[derive(Debug, PartialEq, Eq)]
pub enum Bound {
    /// first login with this serial: may be bound (after the intent is written)
    Free,
    /// bound to this same key: let in
    Same,
    /// bound to another key, or the book cannot be trusted: refuse
    No,
}

impl Serials<'_> {
    fn kept(&self, p: &Path, want_dir: bool) -> bool {
        use std::os::unix::fs::MetadataExt;
        std::fs::symlink_metadata(p).is_ok_and(|m| {
            let kind_ok = if want_dir {
                m.file_type().is_dir()
            } else {
                m.file_type().is_file()
            };
            kind_ok && m.uid() == self.owner_uid && m.mode() & 0o077 == 0
        })
    }

    fn folder_ok(&self) -> bool {
        self.dir.parent().is_some_and(|p| self.kept(p, true)) && self.kept(self.dir, true)
    }

    /// Look the code up without writing anything.
    pub fn look(&self, code: &str, key_fp: &str) -> Bound {
        if !self.folder_ok() || !fp_ok(key_fp) {
            return Bound::No;
        }
        let p = self.dir.join(code);
        match std::fs::symlink_metadata(&p) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Bound::Free,
            Err(_) => Bound::No,
            Ok(_) if self.held(code).as_deref() == Some(key_fp) => Bound::Same,
            Ok(_) => Bound::No,
        }
    }

    /// The key the code is bound to, when its file is one this account alone writes and holds one
    /// fingerprint. The folder is the gate account's: a link is not followed, a pipe is not waited
    /// for and no more is read than a fingerprint's length (afb95 L5: root reads here too).
    pub fn held(&self, code: &str) -> Option<String> {
        use std::io::Read;
        use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
        let p = self.dir.join(code);
        if !self.kept(&p, false) {
            return None;
        }
        let f = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(nix::libc::O_NOFOLLOW | nix::libc::O_NONBLOCK)
            .open(&p)
            .ok()?;
        // what was opened, not what had the name a moment ago
        let m = f.metadata().ok()?;
        if !m.is_file() || m.uid() != self.owner_uid {
            return None;
        }
        let mut t = String::new();
        f.take(64).read_to_string(&mut t).ok()?;
        t.strip_suffix('\n').filter(|k| fp_ok(k)).map(str::to_owned)
    }

    /// Bind the code to this key: the whole line goes into a new temporary file in the same folder,
    /// then a hard link gives it its name (fails when the name exists), then the temporary name goes
    /// (90856 14:50). Two first logins at once: one link wins, the other reads it back. The name
    /// never shows a half-written file.
    ///
    /// c2f0b 12-02 (keys_racing red): the temporary name carries a count kept by this process,
    /// so two binds in one process never share it (pid and the clock alone did, on a clock that
    /// only has microseconds); a name already taken is not used and not removed; and what the
    /// link named is read back, so a bind is `Same` only when the line is this key's.
    pub fn bind(&self, code: &str, key_fp: &str) -> Bound {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        self.bind_at(code, key_fp, &tmp_name(nanos), &|| {})
    }

    /// [`Self::bind`] with the temporary name given; `between` runs after the write and before
    /// the link (a test's hook; a no-op otherwise).
    fn bind_at(&self, code: &str, key_fp: &str, tmp: &str, between: &dyn Fn()) -> Bound {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        if !self.folder_ok() || !fp_ok(key_fp) {
            return Bound::No;
        }
        let tmp = self.dir.join(tmp);
        // a name that is there already is someone else's: not written, not removed
        let Ok(mut f) = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&tmp)
        else {
            return Bound::No;
        };
        let wrote = f
            .write_all(format!("{key_fp}\n").as_bytes())
            .and_then(|()| f.sync_all());
        drop(f);
        between();
        let linked = wrote.and_then(|()| std::fs::hard_link(&tmp, self.dir.join(code)));
        let _ = std::fs::remove_file(&tmp);
        match linked {
            // the link named whatever file the name held: the line must be this key's
            Ok(()) => self.look(code, key_fp),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => self.look(code, key_fp),
            Err(_) => Bound::No,
        }
    }
}

/// One audit line: closed words, codes and fingerprints only; `-` where unknown.
pub fn audit_line(
    customer: &str,
    role: &str,
    cert: Option<&Cert>,
    bind: &str,
    a: &Audit,
    rc: Option<u8>,
) -> String {
    let customer = if name_ok(customer) { customer } else { "-" };
    let role = if ROLES.contains(&role) { role } else { "-" };
    let dash = || "-".to_owned();
    let (id, serial, ca, key) = cert.map_or((dash(), dash(), dash(), dash()), |c| {
        (
            c.key_id.clone(),
            c.serial.to_string(),
            c.ca_fp.clone(),
            c.key_fp.clone(),
        )
    });
    let rc = rc.map_or_else(dash, |r| r.to_string());
    format!(
        "customer={customer} role={role} key_id={id} serial={serial} ca={ca} key={key} bind={bind} action={} ct={} cmd_len={} rc={rc}",
        a.action,
        a.ct.as_deref().unwrap_or("-"),
        a.cmd_len
    )
}

/// Where a run reads and writes on the host.
#[derive(Clone, Copy)]
pub struct Place<'a> {
    pub tables: &'a Path,
    /// customer site operations (`site-plan` / `site-apply` / `site-op-status`); `None` ⇒ refused
    pub ops: Option<(
        crate::site_operation_dispatch::OpPlace<'a>,
        &'a dyn crate::site_operation_dispatch::Worker,
    )>,
    /// the root 0755 folder of the root-written state files ([`BACKUP_FILE`], [`FACTS_FILE`];
    /// hourly timers; 3e53b M1: never the gate account's own home)
    pub state: &'a Path,
    pub rule: TableRule,
    pub serials: Serials<'a>,
    /// the push stage and the run's input (`site-push-put`, IFACE-site-push r1); `None` ⇒ refused
    pub push: Option<Push<'a>>,
    /// Root, asked about every line before it is answered. Not an `Option`: there is no way to
    /// run the gate without it.
    pub root: &'a dyn Root,
}

/// The first line of root's answer when it lets a line through.
pub const CALL_OK: &str = "card_ok";
/// The most `card-call` reads: both lines with their ends.
pub const CALL_MAX: usize = 4096;

/// Printable ASCII only: no line end, no control character.
pub(crate) fn printable(s: &str) -> bool {
    s.bytes().all(|b| (b' '..=b'~').contains(&b))
}

/// What root is told of one line: the certificate sshd accepted and the principal's own words,
/// then the customer's line. `None` when the line cannot be said in one line.
pub fn call_text(
    customer: &str,
    role: &str,
    cert: &Cert,
    serial: &str,
    command: &str,
) -> Option<String> {
    let t = format!(
        "{serial} {} {} {} {customer} {role}\n{command}\n",
        cert.key_fp, cert.ca_fp, cert.valid_before
    );
    (!command.is_empty() && printable(command) && t.len() <= CALL_MAX).then_some(t)
}

/// Root's `card-call`.
pub trait Root {
    /// What it printed and its exit code; `None` when it could not be asked.
    fn ask(&self, text: &str) -> Option<(String, u8)>;
}

/// Root's answer without its first line; `None` when it did not let the line through.
fn let_through(said: Option<(String, u8)>) -> Option<(String, u8)> {
    let (out, rc) = said?;
    let rest = out.strip_prefix(CALL_OK)?.strip_prefix('\n')?;
    Some((rest.to_owned(), rc))
}

/// The lines root answers itself.
fn root_answers(command: &str) -> Option<&'static str> {
    match command {
        "card" => Some("card"),
        "ssh-users" => Some("ssh-users"),
        "ssh-log" => Some("ssh-log"),
        c if c.starts_with("ssh-connect ") => Some("ssh-connect"),
        c if c.starts_with("entry ") => Some("entry"),
        c if c.starts_with("site-code-list ") => Some("site-code-list"),
        c if c.starts_with("site-code-get ") => Some("site-code-get"),
        _ => None,
    }
}

/// `sudo -n <aib-cloud-host> card-call`, the two lines on an input of its own: the customer's
/// (a package may follow on it) is never handed over.
#[derive(Default)]
pub struct HostRoot {
    /// Its fixed words on standard error, for a line it let through (`provider_check`, …).
    pub words: std::cell::RefCell<String>,
}

impl Root for HostRoot {
    fn ask(&self, text: &str) -> Option<(String, u8)> {
        use std::io::Write;
        use std::process::Stdio;
        let mut child = std::process::Command::new("/usr/bin/sudo")
            .arg("-n")
            .arg(crate::site_operation_dispatch::WORKER)
            .arg("card-call")
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .ok()?;
        // at most CALL_MAX bytes: they fit the pipe; the end dropped here ends its input
        let told = child
            .stdin
            .take()
            .is_some_and(|mut i| i.write_all(text.as_bytes()).is_ok());
        let o = child.wait_with_output().ok()?;
        if !told {
            return None;
        }
        let out = String::from_utf8(o.stdout).ok()?;
        // sudo's own words (it was not allowed, …) are not the customer's
        if out.starts_with(CALL_OK) {
            *self.words.borrow_mut() = String::from_utf8_lossy(&o.stderr).into_owned();
        }
        Some((out, u8::try_from(o.status.code()?).ok()?))
    }
}

/// What `site-push-put` needs besides the site-op place: the gate account's stage, root's v2
/// switch (IFACE r1 §5: `/etc/ez2/site-ops-v2-enabled`, never an aibd constant) and the bytes
/// that follow the command (the SSH channel's stdin on the host).
#[derive(Clone, Copy)]
pub struct Push<'a> {
    pub stage: crate::site_push_stage::Stage<'a>,
    pub enabled: &'a Path,
    pub input: &'a std::cell::RefCell<dyn std::io::Read + 'a>,
}

/// One run with its audit (3e53b M1) and the serial rule (design 3pass §2, D): no certificate or no
/// serial code ⇒ refused; the serial bound to another key ⇒ refused; first login ⇒ an intent line
/// is written first, then the binding, then the run. Every answer's line is written before the
/// answer; a line that cannot be written ⇒ only the refusal.
pub fn serve(
    customer: &str,
    role: &str,
    command: Option<&str>,
    cert: Option<&Cert>,
    at: Place,
    pct: &dyn Pct,
    log: &mut dyn FnMut(&str) -> bool,
) -> (String, u8) {
    let refused = || (format!("{REFUSED}\n"), 2u8);
    let len = command.map_or(0, str::len);
    let code = cert.and_then(|c| serial_code(&c.key_id).map(|s| (c, s)));
    let mut bind = match code {
        None => "none",
        Some((c, _)) if c.valid_before.saturating_sub(c.valid_after) > MAX_LIFE => "life_too_long",
        Some((c, s)) => match at.serials.look(s, &c.key_fp) {
            Bound::Same => "same",
            Bound::Free if at.serials.bind_new => "free",
            Bound::Free => "serial_unknown",
            Bound::No => "other",
        },
    };
    if let (Some((c, s)), "free") = (code, bind) {
        let intent = Audit {
            action: "bind",
            ct: None,
            cmd_len: len,
        };
        if !log(&audit_line(customer, role, cert, "intent", &intent, None)) {
            return refused();
        }
        bind = match at.serials.bind(s, &c.key_fp) {
            Bound::Same => "new",
            _ => "other",
        };
    }
    let serial = code.map(|(_, s)| s);
    // the binding was the first look; root's is the one that counts, before anything is read
    // from the customer or said to them
    let root = match (code, command) {
        (Some((c, s)), Some(line)) if matches!(bind, "same" | "new") => {
            let_through(call_text(customer, role, c, s, line).and_then(|t| at.root.ask(&t)))
        }
        _ => None,
    };
    if root.is_none() && matches!(bind, "same" | "new") {
        bind = "card_refused";
    }
    let (out, rc, a) = if let Some((said, root_rc)) = root {
        let line = command.unwrap_or("");
        if let Some(action) = root_answers(line) {
            let a = Audit {
                action,
                ct: None,
                cmd_len: len,
            };
            (said, root_rc, a)
        } else if is_site_op(line) {
            site_op(customer, role, line, serial, at, len, &said)
        } else {
            decide(customer, role, command, at.tables, at.state, at.rule, pct)
        }
    } else {
        let a = Audit {
            action: "refused",
            ct: None,
            cmd_len: len,
        };
        let (o, r) = refused();
        (o, r, a)
    };
    if !log(&audit_line(customer, role, cert, bind, &a, Some(rc))) {
        return refused(); // M1: no line, no answer
    }
    (out, rc)
}

/// Root's push ledger of one of the tenant's own sites (`None`: none, or not the tenant's).
fn ledger_of(
    place: crate::site_operation_dispatch::OpPlace,
    state: &Path,
    sites: &[(&str, &str)],
    code: &str,
) -> Option<String> {
    if !sites.iter().any(|(c, _)| *c == code) {
        return None;
    }
    (place.read_policy)(
        &crate::site_push_plan::ledger_path(state, code),
        place.root_uid,
        1024 * 1024,
    )
}

/// `site-plan …`, `site-apply …`, `site-op-status …`: the write path, kept apart from [`decide`].
fn is_site_op(command: &str) -> bool {
    [
        "site-plan ",
        "site-apply ",
        "site-op-status ",
        "site-dns-check ",
        "site-push-put ",
        "stage-push-apply ",
        "site-push-list ",
    ]
    .iter()
    .any(|p| command.starts_with(p))
}

/// The owner's site operations (CONTRACT-acmetrade-site-ops-216d5-1201): the tenant from the
/// host's `--customer`, the serial code from the accepted certificate; every refusal is the one
/// refusal. Closed unless [`Place::ops`] is set and its root switch exists.
fn site_op(
    customer: &str,
    role: &str,
    command: &str,
    serial: Option<&str>,
    at: Place,
    cmd_len: usize,
    said: &str,
) -> (String, u8, Audit) {
    use crate::signedplan;
    use crate::site_operation_dispatch as d;
    let words: Vec<&str> = command.split(' ').collect();
    let action: &'static str = match words.first() {
        Some(&"site-plan") => "site-plan",
        Some(&"site-apply") => "site-apply",
        Some(&"site-dns-check") => "site-dns-check",
        Some(&"site-push-put") => "site-push-put",
        Some(&"stage-push-apply") => "stage-push-apply",
        Some(&"site-push-list") => "site-push-list",
        _ => "site-op-status",
    };
    let refuse = || {
        (
            format!("{REFUSED}\n"),
            2u8,
            Audit {
                action: "refused",
                ct: None,
                cmd_len,
            },
        )
    };
    let (Some((place, worker)), Some(serial)) = (at.ops, serial) else {
        return refuse();
    };
    // the DNS check only reads (SPEC-custom-domain-fields §3): a viewer may ask it too
    if role != "owner" && !(role == "viewer" && action == "site-dns-check") {
        return refuse();
    }
    let Some((mine, _)) = own_table(at.tables, customer, at.rule) else {
        return refuse();
    };
    // every domain of every table: a new name must be no one's
    let mut all: Vec<Ct> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(at.tables) {
        for e in rd.flatten() {
            let name = e.file_name();
            if let Some(c) = name.to_str().and_then(|n| n.strip_suffix(".list")) {
                match read_table(at.tables, c, at.rule) {
                    Some(t) => all.extend(t),
                    None => return refuse(),
                }
            }
        }
    } else {
        return refuse();
    }
    let tenant = d::Tenant {
        name: customer,
        serial,
        sites: mine
            .iter()
            .map(|c| (c.code.as_str(), c.domain.as_str()))
            .collect(),
        taken_domains: all.iter().map(|c| c.domain.as_str()).collect(),
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |t| t.as_secs());
    // 08de5 REVIEW L3: the proof is everything after the first space (JSON may hold spaces;
    // parse_apply_proof still takes only plan_id and signature)
    // IFACE-site-push r1 §1: a sign-none push onto a stage site, no signature (D1, owner only)
    if let Some(json) = command.strip_prefix("stage-push-apply ") {
        let Some(push) = at.push else {
            return refuse();
        };
        let marker = |code: &str| {
            (place.read_policy)(
                &crate::site_push_plan::marker_path(place.etc, code),
                place.root_uid,
                64,
            )
        };
        let ledger = |code: &str| ledger_of(place, at.state, &tenant.sites, code);
        let facts = crate::site_push_plan::ApplyFacts {
            open: (place.read_policy)(push.enabled, place.root_uid, 64).is_some(),
            sites: &tenant.sites,
            marker: &marker,
            ledger: &ledger,
        };
        let who = crate::site_push_stage::Who {
            tenant: customer,
            serial,
        };
        return match crate::site_push_plan::stage_apply(
            place, push.stage, &facts, who, json, now, worker,
        ) {
            Err(code) => {
                let (out, rc, audit) = refuse();
                (format!("{out}code {code}\n"), rc, audit)
            }
            Ok(out) => (
                out,
                0,
                Audit {
                    action,
                    ct: None,
                    cmd_len,
                },
            ),
        };
    }
    let answer = match (command.strip_prefix("site-apply "), words.as_slice()) {
        (Some(json), _) => d::apply(place, &tenant, json, now, worker),
        // DESIGN-gate-signed-ops r1: the plan names the member root said for this card
        (None, ["site-plan", rest @ ..])
            if rest.first().is_some_and(|w| signedplan::is_action(w)) =>
        {
            match signedplan::plan(place, &tenant, signedplan::member_of(said), rest, now) {
                Some(Err(code)) => {
                    let (out, rc, audit) = refuse();
                    return (format!("{out}code {code}\n"), rc, audit);
                }
                Some(Ok(out)) => Ok(out),
                None => Err(()),
            }
        }
        (None, ["site-plan", a @ ("archive" | "remove" | "golive"), target]) => {
            d::plan(place, &tenant, a, target, now)
        }
        // IFACE-site-push r1 §1: a v2 plan for one of the tenant's stage sites, from this card's put
        (None, ["site-plan", "push", code, kind, slug, put_id]) => {
            let Some(push) = at.push else {
                return refuse();
            };
            let marker = (place.read_policy)(
                &crate::site_push_plan::marker_path(place.etc, code),
                place.root_uid,
                64,
            );
            let ledger = ledger_of(place, at.state, &tenant.sites, code);
            let facts = crate::site_push_plan::Facts {
                open: (place.read_policy)(push.enabled, place.root_uid, 64).is_some(),
                sites: &tenant.sites,
                marker: marker.as_deref(),
                ledger: ledger.as_deref(),
            };
            let who = crate::site_push_stage::Who {
                tenant: customer,
                serial,
            };
            match crate::site_push_plan::plan_push(
                place,
                push.stage,
                &facts,
                who,
                [code, kind, slug, put_id],
                now,
            ) {
                Err(code) => {
                    let (out, rc, audit) = refuse();
                    return (format!("{out}code {code}\n"), rc, audit);
                }
                Ok(out) => Ok(out),
            }
        }
        // IFACE-site-push r1 §1: take back the site's last push, from root's ledger
        (None, ["site-plan", "push-undo", code, push_id]) => {
            let Some(push) = at.push else {
                return refuse();
            };
            let marker = (place.read_policy)(
                &crate::site_push_plan::marker_path(place.etc, code),
                place.root_uid,
                64,
            );
            let ledger = ledger_of(place, at.state, &tenant.sites, code);
            let facts = crate::site_push_plan::Facts {
                open: (place.read_policy)(push.enabled, place.root_uid, 64).is_some(),
                sites: &tenant.sites,
                marker: marker.as_deref(),
                ledger: ledger.as_deref(),
            };
            let who = crate::site_push_stage::Who {
                tenant: customer,
                serial,
            };
            match crate::site_push_plan::plan_push_undo(
                place,
                &facts,
                who,
                [code, push_id],
                ledger.as_deref(),
                now,
            ) {
                Err(code) => {
                    let (out, rc, audit) = refuse();
                    return (format!("{out}code {code}\n"), rc, audit);
                }
                Ok(out) => Ok(out),
            }
        }
        // IFACE-site-push r1 §1: the site's last 20 pushes, newest last
        (None, ["site-push-list", code]) => {
            if !tenant.sites.iter().any(|(c, _)| c == code) {
                let (out, rc, audit) = refuse();
                return (format!("{out}code site_not_yours\n"), rc, audit);
            }
            match ledger_of(place, at.state, &tenant.sites, code) {
                None => Ok(String::new()),
                Some(t) => match crate::site_push_plan::ledger_rows(&t) {
                    Some(rows) => Ok(rows
                        .iter()
                        .skip(rows.len().saturating_sub(20))
                        .map(crate::site_push_plan::Row::line)
                        .collect()),
                    None => Err(()),
                },
            }
        }
        // SPEC-custom-domain-fields §1.4: a domain-only reason after the one refusal line
        (None, ["site-plan", "create", target, www @ ..]) if www.len() <= 1 => {
            match d::plan_with(place, &tenant, "create", target, www.first().copied(), now) {
                Err(Some(code)) => {
                    let (out, rc, audit) = refuse();
                    return (format!("{out}code {code}\n"), rc, audit);
                }
                other => other.map_err(|_| ()),
            }
        }
        (None, ["site-op-status", op]) => d::status(place, &tenant, op, now),
        // IFACE-site-push r1 §1: the package follows on stdin; every refusal names its word
        (None, ["site-push-put", code, sha256, size]) => {
            let Some(push) = at.push else {
                return refuse();
            };
            let open = (place.read_policy)(push.enabled, place.root_uid, 64).is_some();
            let Ok(mut input) = push.input.try_borrow_mut() else {
                return refuse();
            };
            match crate::site_push_stage::gate_put(
                push.stage,
                open,
                &tenant.sites.iter().map(|(c, _)| *c).collect::<Vec<_>>(),
                crate::site_push_stage::Who {
                    tenant: customer,
                    serial,
                },
                [code, sha256, size],
                &mut *input,
                now,
            ) {
                Err(code) => {
                    let (out, rc, audit) = refuse();
                    return (format!("{out}code {code}\n"), rc, audit);
                }
                Ok(out) => Ok(out),
            }
        }
        (None, ["site-dns-check", domain]) => {
            match d::dns_check(place, &tenant, domain, now, &d::DoH) {
                Err(Some(code)) => {
                    let (out, rc, audit) = refuse();
                    return (format!("{out}code {code}\n"), rc, audit);
                }
                other => other.map_err(|_| ()),
            }
        }
        _ => Err(()),
    };
    match answer {
        Ok(out) => (
            out,
            0,
            Audit {
                action,
                ct: None,
                cmd_len,
            },
        ),
        Err(()) => refuse(),
    }
}

/// The host journal through its native socket, so the record's `_EXE` is the gate itself (90856 /
/// 6770f 14:49; `logger` made it `logger`) and `_UID` is the gate's account; `false` when not sent.
pub fn journal(line: &str) -> bool {
    journal_as("ez2-host-gate", line)
}

/// The same under another program's word (root's `card-call`).
pub(crate) fn journal_as(ident: &str, line: &str) -> bool {
    let line: String = line.chars().filter(|c| !c.is_control()).collect();
    let msg =
        format!("SYSLOG_IDENTIFIER={ident}\nSYSLOG_FACILITY=10\nPRIORITY=6\nMESSAGE={line}\n");
    std::os::unix::net::UnixDatagram::unbound()
        .and_then(|s| s.send_to(msg.as_bytes(), "/run/systemd/journal/socket"))
        .is_ok_and(|n| n == msg.len())
}

/// The real host: `sudo -n pct …` with the vmid only (sudoers allows exactly these two, 6770f's
/// sheet C). Output parsed into a word / two numbers; the raw text never goes back.
pub struct HostPct;

impl HostPct {
    fn pct(args: &[&str]) -> Result<String, ()> {
        let o = std::process::Command::new("/usr/bin/sudo")
            .arg("-n")
            .arg("/usr/sbin/pct")
            .args(args)
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|_| ())?;
        if !o.status.success() {
            return Err(());
        }
        String::from_utf8(o.stdout).map_err(|_| ())
    }
}

/// `pct status <vmid>` → `status: running`.
pub fn parse_status(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.strip_prefix("status:"))
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// `pct df <vmid>` → the `rootfs` row's size and used (bytes or K/M/G/T suffixed, as pct prints).
/// 〔沒驗:代管主機那版 pct df 的欄位;6770f 單 C 空做時量一次〕
pub fn parse_df(text: &str) -> Option<(u64, u64)> {
    let row = text.lines().find(|l| l.starts_with("rootfs"))?;
    let f: Vec<&str> = row.split_whitespace().collect();
    // MP Volume Size Used Avail Use% Path
    let size = bytes(f.get(2)?)?;
    let used = bytes(f.get(3)?)?;
    Some((used, size))
}

fn bytes(s: &str) -> Option<u64> {
    let (num, mult) = match s.chars().last()? {
        'K' => (&s[..s.len() - 1], 1u64 << 10),
        'M' => (&s[..s.len() - 1], 1 << 20),
        'G' => (&s[..s.len() - 1], 1 << 30),
        'T' => (&s[..s.len() - 1], 1 << 40),
        c if c.is_ascii_digit() => (s, 1),
        _ => return None,
    };
    let v: f64 = num.parse().ok()?;
    (v.is_finite() && v >= 0.0).then_some((v * mult as f64) as u64)
}

/// A cgroup v2 `memory.current`: plain bytes.
pub fn parse_mem_current(text: &str) -> Option<u64> {
    let t = text.trim();
    (!t.is_empty() && t.bytes().all(|b| b.is_ascii_digit()))
        .then(|| t.parse().ok())
        .flatten()
}

/// Working set in bytes: `memory.current` minus `inactive_file` from `memory.stat`.
pub fn parse_mem_working_set(current_text: &str, stat_text: &str) -> Option<u64> {
    let current = parse_mem_current(current_text)?;
    let inactive = stat_text.lines().find_map(|l| {
        let (k, v) = l.split_once(' ')?;
        (k == "inactive_file").then(|| parse_mem_current(v))?
    })?;
    Some(current.saturating_sub(inactive))
}

/// A cgroup v2 `memory.max`: bytes, or `max` (no limit ⇒ `Some(None)`).
pub fn parse_mem_max(text: &str) -> Option<Option<u64>> {
    match text.trim() {
        "max" => Some(None),
        t => parse_mem_current(t).map(Some),
    }
}

/// A cgroup v2 `cpu.max` (`<quota> <period>` or `max <period>`): the limit in thousandths of a
/// core, `Some(None)` for no limit.
pub fn parse_cpu_max(text: &str) -> Option<Option<u64>> {
    let f: Vec<&str> = text.split_whitespace().collect();
    let [quota, period] = f.as_slice() else {
        return None;
    };
    let period = parse_mem_current(period).filter(|p| *p > 0)?;
    if *quota == "max" {
        return Some(None);
    }
    let quota = parse_mem_current(quota)?;
    Some(Some(quota.saturating_mul(1000) / period))
}

/// The one second between the two CPU reads.
// a named exception to ADR 0005: one fixed wait inside a one-shot forced command that has no
// timer loop of its own (like cfdns::listing)
#[allow(clippy::disallowed_methods)]
fn one_second() {
    std::thread::sleep(std::time::Duration::from_secs(1));
}

/// A cgroup v2 `cpu.stat`: its `usage_usec`.
pub fn parse_cpu_usec(text: &str) -> Option<u64> {
    text.lines()
        .find_map(|l| l.strip_prefix("usage_usec "))
        .and_then(parse_mem_current)
}

/// CPU used between two `usage_usec` reads `wall_usec` apart, in thousandths of one core.
pub fn cpu_thousandths(u0: u64, u1: u64, wall_usec: u64) -> Option<u64> {
    (wall_usec > 0 && u1 >= u0).then(|| (u1 - u0).saturating_mul(1000) / wall_usec)
}

impl Pct for HostPct {
    fn status(&self, vmid: u32) -> Result<String, ()> {
        parse_status(&Self::pct(&["status", &vmid.to_string()])?).ok_or(())
    }
    fn disk(&self, vmid: u32) -> Result<(u64, u64), ()> {
        parse_df(&Self::pct(&["df", &vmid.to_string()])?).ok_or(())
    }
    /// The containers' cgroup files, read as the gate's own account (no sudo: DECISION-council-
    /// ez2scope §7, no new sudoers line); the CPU is `usage_usec` read twice a second apart, once
    /// for all. 〔沒驗:代管主機上 /sys/fs/cgroup/lxc/<vmid>/ 的路徑與 ez2host 讀不讀得到;讀不到 =
    /// unknown〕
    fn usage(&self, vmids: &[u32]) -> Vec<Use> {
        let read = |vmid: u32, f: &str| {
            std::fs::read_to_string(format!("/sys/fs/cgroup/lxc/{vmid}/{f}")).ok()
        };
        let usec = |vmid: u32| read(vmid, "cpu.stat").as_deref().and_then(parse_cpu_usec);
        let t0 = std::time::Instant::now();
        let first: Vec<Option<u64>> = vmids.iter().map(|v| usec(*v)).collect();
        if first.iter().any(Option::is_some) {
            one_second();
        }
        let wall = u64::try_from(t0.elapsed().as_micros()).unwrap_or(u64::MAX);
        vmids
            .iter()
            .zip(first)
            .map(|(v, u0)| Use {
                mem: read(*v, "memory.current")
                    .zip(read(*v, "memory.stat"))
                    .and_then(|(c, st)| parse_mem_working_set(&c, &st)),
                mem_max: read(*v, "memory.max").as_deref().and_then(parse_mem_max),
                cpu: u0
                    .zip(usec(*v))
                    .and_then(|(a, b)| cpu_thousandths(a, b, wall)),
                cpu_max: read(*v, "cpu.max").as_deref().and_then(parse_cpu_max),
            })
            .collect()
    }
}

/// The `disk` / `mem` / `cpu` lines of one site.
fn use_lines(out: &mut String, c: &Ct, u: Use, pct: &dyn Pct) {
    let n = |v: Option<u64>| v.map_or_else(|| "unknown".into(), |v| v.to_string());
    let lim = |v: Option<Option<u64>>| match v {
        None => "unknown".to_owned(),
        Some(None) => "none".to_owned(),
        Some(Some(v)) => v.to_string(),
    };
    let (du, ds) = pct
        .disk(c.vmid)
        .map_or((None, None), |(u, s)| (Some(u), Some(s)));
    let d = &c.domain;
    out.push_str(&format!("disk {d} {} {}\n", n(du), n(ds)));
    out.push_str(&format!("mem {d} {} {}\n", n(u.mem), lim(u.mem_max)));
    out.push_str(&format!("cpu {d} {} {}\n", n(u.cpu), lim(u.cpu_max)));
}

/// One site's backup word from the book: the day, `none`, or `unknown`.
fn backup_word(book: Option<&[BackupDay]>, vmid: u32) -> String {
    match book.map(|b| b.iter().find(|(v, _)| *v == vmid)) {
        Some(Some((_, Some(d)))) => day_word(*d),
        Some(Some((_, None))) => "none".to_owned(),
        _ => "unknown".to_owned(),
    }
}

/// A day as `YYYY-MM-DD`.
fn day_word((y, m, d): (u16, u8, u8)) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}

/// A state file is taken only when it is this new.
pub const BACKUP_FRESH_SECS: u64 = 26 * 3600;

/// The backup state file in the state folder (`aib-cloud-host backup last`, root timer).
pub const BACKUP_FILE: &str = "backup-last";

/// The site facts file in the state folder (`aib-cloud-host site facts`, root timer; 6770f 23:27).
pub const FACTS_FILE: &str = "site-facts";

/// A root-written state file's text: its folder and the one above kept like the tables' (3e53b
/// M1); a plain file, the owner's, nobody else may write, not a link (the name checked, then the
/// opened file is the one checked), at most 64 KB, written within [`BACKUP_FRESH_SECS`]; else
/// `None`.
fn kept_text(path: &Path, rule: TableRule, now: std::time::SystemTime) -> Option<String> {
    kept_text_aged(path, rule, now).map(|(t, _)| t)
}

/// [`kept_text`] with the file's age in seconds (the mask book: the page judges how fresh).
fn kept_text_aged(
    path: &Path,
    rule: TableRule,
    now: std::time::SystemTime,
) -> Option<(String, u64)> {
    use std::os::unix::fs::MetadataExt;
    // 3e53b M1: the folder and the one above it are root's, nobody else may write, not links
    // (the tables' rule), so the gate's own account cannot rename, remove or swap the file
    let dir_kept = |p: &Path| {
        std::fs::symlink_metadata(p).is_ok_and(|m| {
            m.file_type().is_dir() && m.uid() == rule.owner_uid && m.mode() & 0o022 == 0
        })
    };
    let dir = path.parent()?;
    if !dir_kept(dir) || !dir.parent().is_some_and(dir_kept) {
        return None;
    }
    let before = std::fs::symlink_metadata(path).ok()?;
    if !before.file_type().is_file() || before.uid() != rule.owner_uid || before.mode() & 0o022 != 0
    {
        return None;
    }
    let f = std::fs::File::open(path).ok()?;
    let m = f.metadata().ok()?;
    if m.dev() != before.dev() || m.ino() != before.ino() || m.len() > 65_536 {
        return None;
    }
    let age = now.duration_since(m.modified().ok()?).ok()?;
    if age.as_secs() > BACKUP_FRESH_SECS {
        return None;
    }
    let mut text = String::new();
    std::io::Read::read_to_string(&mut std::io::Read::take(f, 65_536), &mut text).ok()?;
    Some((text, age.as_secs()))
}

/// The mask book (`ct mask-check-all`, root timer every five minutes; ebab8 20:43 第 3 項):
/// what it says of each CT and its age, kept like the other state files; `None` = no book, or
/// one not kept, older than a day, or with a line out of shape.
pub fn mask_book(
    path: &Path,
    rule: TableRule,
    now: std::time::SystemTime,
) -> Option<(Vec<(u32, String)>, u64)> {
    let (text, age) = kept_text_aged(path, rule, now)?;
    Some((aib_cloud::mask::book_read(&text)?, age))
}

/// One site's mask line for the owner: `mask <domain> ok|fail <code>|stopped <age>`;
/// `mask <domain> none` when a good book does not name the site's CT (not measured yet);
/// `mask <domain> unread` when there is no book, or it is not kept, older than a day or out of
/// shape (f163c faabe75b80 M1 / ebab8 21:07: a check that stopped is red, never grey).
fn mask_line(domain: &str, vmid: u32, book: Option<&(Vec<(u32, String)>, u64)>) -> String {
    let Some((b, age)) = book else {
        return format!("mask {domain} unread\n");
    };
    match b.iter().find(|(c, _)| *c == vmid) {
        Some((_, v)) => format!("mask {domain} {v} {age}\n"),
        None => format!("mask {domain} none\n"),
    }
}

/// A WP or PHP version as the facts file may say it: 2 to 4 dotted numbers, at most 10 (so
/// `ver <47> wp <10> php <10>` is 80).
pub fn version_ok(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    s.len() <= 10
        && (2..=4).contains(&parts.len())
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// One container's versions: `(wp, php)`, each `None` when the file says `unknown`.
type Facts = (u32, Option<String>, Option<String>);

/// The site facts file (6770f 23:27, F24): `ver <vmid> <wp|unknown> <php|unknown>` lines, kept and
/// as fresh as the backup file; a version not of [`version_ok`]'s shape, a vmid twice, the word
/// `unknown` alone or any other line ⇒ `None` (every site unknown).
pub fn facts_book(path: &Path, rule: TableRule, now: std::time::SystemTime) -> Option<Vec<Facts>> {
    let text = kept_text(path, rule, now)?;
    let mut out: Vec<Facts> = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let ["ver", vmid, wp, php] = line.split(' ').collect::<Vec<_>>()[..] else {
            return None;
        };
        let vmid: u32 = vmid.parse().ok().filter(|v| *v > 0)?;
        let v = |w: &str| -> Option<Option<String>> {
            match w {
                "unknown" => Some(None),
                w if version_ok(w) => Some(Some(w.to_owned())),
                _ => None,
            }
        };
        let (wp, php) = (v(wp)?, v(php)?);
        if out.iter().any(|(x, _, _)| *x == vmid) {
            return None;
        }
        out.push((vmid, wp, php));
    }
    Some(out)
}

/// One container's newest backup day: `None` = the host says there is none.
type BackupDay = (u32, Option<(u16, u8, u8)>);

/// The backup state file (DESIGN-ez2host-batch1-shapes-6770f-1130 §2: `aib-cloud-host backup
/// last`, a root timer, hourly): `ct <vmid> <YYYY-MM-DD|none>` lines. Kept like the tables (a
/// plain file, the owner's, nobody else may write, not a link); older than 26 hours, the word
/// `unknown` (the host could not list), or one bad line ⇒ `None` (every site `unknown`, never
/// an old date passed off as new).
pub fn backup_book(
    path: &Path,
    rule: TableRule,
    now: std::time::SystemTime,
) -> Option<Vec<BackupDay>> {
    let text = kept_text(path, rule, now)?;
    let mut out: Vec<BackupDay> = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let ["ct", vmid, day] = line.split(' ').collect::<Vec<_>>()[..] else {
            return None;
        };
        let vmid: u32 = vmid.parse().ok().filter(|v| *v > 0)?;
        let day = if day == "none" {
            None
        } else {
            Some(term_date(day)?)
        };
        if out.iter().any(|(v, _)| *v == vmid) {
            return None;
        }
        out.push((vmid, day));
    }
    Some(out)
}

/// `ez2-host-gate --check-tables` (ebab8 11-30, 6770f): every `<customer>.list` in `dir` through
/// [`own_table`], one `<customer> ok|bad|clash` line each, sorted (`clash`:
/// the table alone is fine, the cross-check with the others is not); exit 0 only when there is at least one
/// table and every one is ok. Reads the tables only: no certificate, no container, no serial book.
/// The principal file's forced command carries fixed arguments, so a customer cannot reach it.
pub fn check_tables(dir: &Path, rule: TableRule) -> (String, u8) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return ("tables_unreadable\n".into(), 1);
    };
    let mut names: Vec<String> = Vec::new();
    for e in rd {
        let Ok(e) = e else {
            return ("tables_unreadable\n".into(), 1);
        };
        if let Some(n) = e.file_name().to_str().and_then(|n| n.strip_suffix(".list")) {
            names.push(n.to_owned());
        }
    }
    names.sort();
    let mut out = String::new();
    let mut bad = names.is_empty();
    for n in &names {
        // ok; bad = its own lines or keeping; clash = fine alone, but shares with another table
        // (or another table is bad)
        let word = if own_table(dir, n, rule).is_some() {
            "ok"
        } else if read_table(dir, n, rule).is_some() {
            "clash"
        } else {
            "bad"
        };
        bad |= word != "ok";
        // a name not of the customer shape is shown by its length only
        let shown = if name_ok(n) {
            n.clone()
        } else {
            format!("name_of_{}_bytes", n.len())
        };
        out.push_str(&format!("{shown} {word}\n"));
    }
    if names.is_empty() {
        out.push_str("no_tables\n");
    }
    (out, u8::from(bad))
}

/// The host never asked: every container part `unknown`.
struct NoHost;

impl Pct for NoHost {
    fn status(&self, _: u32) -> Result<String, ()> {
        Err(())
    }
    fn disk(&self, _: u32) -> Result<(u64, u64), ()> {
        Err(())
    }
    fn usage(&self, vmids: &[u32]) -> Vec<Use> {
        vec![Use::default(); vmids.len()]
    }
}

/// `--try <dir> <customer> <role> <command>`: one action against `<dir>/<customer>.list` and
/// the state files in `<dir>` ([`BACKUP_FILE`], [`FACTS_FILE`]), all kept by the folder's owner (fake tables on a test machine), the host
/// never asked. The same parse and answer as a real run.
pub fn try_on(dir: &Path, customer: &str, role: &str, command: &str) -> (String, u8) {
    use std::os::unix::fs::MetadataExt;
    let Ok(m) = std::fs::metadata(dir) else {
        return (format!("{REFUSED}\n"), 2);
    };
    let rule = TableRule::host(m.uid());
    let (out, rc, _) = decide(customer, role, Some(command), dir, dir, rule, &NoHost);
    (out, rc)
}

/// The binary's arguments: exactly `--customer <c> --role <r>` (from the principal file).
pub fn args(a: &[String]) -> Option<(&str, &str)> {
    match a {
        [c1, customer, r1, role] if c1 == "--customer" && r1 == "--role" => {
            Some((customer.as_str(), role.as_str()))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    struct Fake;

    impl Pct for Fake {
        fn status(&self, vmid: u32) -> Result<String, ()> {
            Ok(if vmid == 137 { "stopped" } else { "running" }.into())
        }
        fn disk(&self, vmid: u32) -> Result<(u64, u64), ()> {
            Ok((u64::from(vmid) * 1000, 8_000_000))
        }
        fn usage(&self, vmids: &[u32]) -> Vec<Use> {
            vmids
                .iter()
                .map(|v| {
                    if *v == 137 {
                        // a stopped one: nothing read
                        return Use::default();
                    }
                    Use {
                        mem: Some(u64::from(*v) * 10),
                        mem_max: Some(Some(4_000_000)),
                        cpu: Some(250),
                        cpu_max: Some(None),
                    }
                })
                .collect()
        }
    }

    /// A pct that fails the test if asked: refusals are decided from the table alone (M8).
    struct NeverAsked;

    impl Pct for NeverAsked {
        fn status(&self, vmid: u32) -> Result<String, ()> {
            panic!("reason: asked_the_host_for {vmid}")
        }
        fn disk(&self, vmid: u32) -> Result<(u64, u64), ()> {
            panic!("reason: asked_the_host_for {vmid}")
        }
        fn usage(&self, vmids: &[u32]) -> Vec<Use> {
            panic!("reason: asked_the_host_for {vmids:?}")
        }
    }

    /// `<base>/ez2/customers` like the host's `/etc/ez2/customers`, removed when dropped (this crate
    /// has no tempfile).
    struct Dir(std::path::PathBuf);

    impl Dir {
        fn path(&self) -> std::path::PathBuf {
            self.0.join("ez2").join("customers")
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Root lets every line through (its own looks are tested in `cardcall`).
    struct Yes;
    impl Root for Yes {
        fn ask(&self, _: &str) -> Option<(String, u8)> {
            Some((format!("{CALL_OK}\n"), 0))
        }
    }

    fn tables() -> (Dir, TableRule) {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let d = Dir(std::env::temp_dir().join(format!(
            "aib-gate-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        )));
        let _ = std::fs::remove_dir_all(&d.0);
        std::fs::create_dir_all(d.path()).unwrap();
        for p in [d.0.join("ez2"), d.path()] {
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        std::fs::write(
            d.path().join("acmetrade.list"),
            "# 將能\nct abcd2345 101 s-abcd23 wabcd2345.example.com\nct qrst6723 137 s-qrst67 wqrst6723.example.com\n",
        )
        .unwrap();
        std::fs::write(
            d.path().join("other.list"),
            "ct zzzz7777 102 s-zzzz77 wzzzz7777.example.com\n",
        )
        .unwrap();
        // a table outside the folder (no cross-check sees it): what a path out of the folder or a
        // link would reach
        std::fs::write(
            d.0.join("ez2").join("stray.list"),
            "ct ssss2222 150 s-ssss22 wssss2222.example.com\n",
        )
        .unwrap();
        for f in ["acmetrade.list", "other.list"] {
            std::fs::set_permissions(d.path().join(f), std::fs::Permissions::from_mode(0o644))
                .unwrap();
        }
        let uid = std::fs::metadata(&d.0).unwrap().uid();
        (d, TableRule::host(uid))
    }

    fn go(d: &Path, rule: TableRule, role: &str, cmd: Option<&str>, p: &dyn Pct) -> (String, u8) {
        run("acmetrade", role, cmd, d, rule, p)
    }

    /// CONTRACT §43: the owner's site list says which sites may be archived; a viewer's does
    /// not carry codes at all.
    #[test]
    fn the_owners_site_list_says_which_sites_may_be_archived() {
        // the scratch folder sits under a user's tree: the marker itself is read, not its parents
        fn marks_reader(p: &Path, _uid: u32, max: usize) -> Option<String> {
            let t = std::fs::read_to_string(p).ok()?;
            (t.len() <= max).then_some(t)
        }
        let (d, rule) = tables();
        let rule = TableRule {
            read_policy: marks_reader,
            ..rule
        };
        std::fs::write(
            d.path().join("acmetrade.list"),
            "ct abcd2345 101 s-a1b2c3 shop.example.com\nct qrst6723 137 site12 blog.example.com\n",
        )
        .unwrap();
        let marks = d.path().parent().unwrap().join(ARCHIVED_DIR);
        std::fs::create_dir_all(&marks).unwrap();
        std::fs::write(marks.join("qrst6723"), "archived\n").unwrap();
        let (out, rc) = go(&d.path(), rule, "owner", Some("sites"), &Fake);
        assert_eq!(
            (out.as_str(), rc),
            // f163c M1: the same bytes aibd's sites_of reads (fixtures/site-ops/README.md)
            (include_str!("../fixtures/site-ops/sites-owner.txt"), 0),
            "reason: sites_can_archive"
        );
        let (out, _) = go(&d.path(), rule, "viewer", Some("sites"), &Fake);
        assert!(
            !out.contains("archive ") && !out.contains("remove "),
            "reason: sites_can_archive_owner_only"
        );
        // archived but still running (the worker stops it first): not yet removable
        std::fs::write(marks.join("abcd2345"), "archived\n").unwrap();
        let (out, _) = go(&d.path(), rule, "owner", Some("sites"), &Fake);
        assert!(
            out.contains("remove shop.example.com abcd2345 no\n")
                && out.contains("remove blog.example.com qrst6723 yes\n"),
            "reason: sites_remove_needs_stopped {out}"
        );
        // a marker that is not exactly `archived` gives no remove line
        std::fs::write(marks.join("qrst6723"), "archived later\n").unwrap();
        let (out, _) = go(&d.path(), rule, "owner", Some("sites"), &Fake);
        assert!(
            !out.contains("remove blog.example.com"),
            "reason: sites_remove_needs_marker {out}"
        ); // ebab8 20:43 第 3 項: the mask book's verdict and age, the owner's only; a CT the book
           // does not name, or a book out of shape, is `none`
        {
            use std::os::unix::fs::PermissionsExt;
            let book = d.path().parent().unwrap().join(aib_cloud::mask::BOOK_NAME);
            std::fs::write(&book, "mask 137 fail mask_userns_open\n").unwrap();
            std::fs::set_permissions(&book, std::fs::Permissions::from_mode(0o644)).unwrap();
            let (out, _) = go(&d.path(), rule, "owner", Some("sites"), &Fake);
            let blog = out
                .lines()
                .find(|l| l.starts_with("mask blog.example.com "))
                .unwrap_or("");
            assert!(
                blog.strip_prefix("mask blog.example.com fail mask_userns_open ")
                    .is_some_and(|a| a.parse::<u64>().is_ok_and(|a| a < 60)),
                "reason: sites_mask_verdict_age {out}"
            );
            assert!(
                out.contains("mask shop.example.com none\n"),
                "reason: sites_mask_unnamed_none {out}"
            );
            let (out, _) = go(&d.path(), rule, "viewer", Some("sites"), &Fake);
            assert!(
                !out.contains("mask "),
                "reason: sites_mask_owner_only {out}"
            );
            // f163c faabe75b80 M1: a book out of shape, older than a day, or gone is unread (red),
            // never grey
            std::fs::write(&book, "mask 137 fail made_up\n").unwrap();
            let (out, _) = go(&d.path(), rule, "owner", Some("sites"), &Fake);
            assert!(
                out.contains("mask blog.example.com unread\n")
                    && out.contains("mask shop.example.com unread\n"),
                "reason: sites_mask_bad_book_unread {out}"
            );
            std::fs::write(&book, "mask 137 stopped\n").unwrap();
            let old = std::time::SystemTime::now() - std::time::Duration::from_secs(27 * 3600);
            std::fs::File::options()
                .write(true)
                .open(&book)
                .and_then(|f| f.set_modified(old))
                .unwrap();
            let (out, _) = go(&d.path(), rule, "owner", Some("sites"), &Fake);
            assert!(
                out.contains("mask blog.example.com unread\n"),
                "reason: sites_mask_27h_unread {out}"
            );
            let _ = std::fs::remove_file(&book);
            let (out, _) = go(&d.path(), rule, "owner", Some("sites"), &Fake);
            assert!(
                out.contains("mask blog.example.com unread\n"),
                "reason: sites_mask_gone_unread {out}"
            );
        }
    }

    /// fc7f9 12:20 / 12:39: the owner's sites says `golive <domain> <code> no` for an own
    /// domain's site waiting for DNS only (go-live not open yet); never for a live site, never
    /// to a viewer.
    #[test]
    fn the_owners_site_list_says_golive_only_for_a_site_waiting_for_dns() {
        let (d, rule) = tables();
        std::fs::write(
            d.path().join("acmetrade.list"),
            "ct abcd2345 101 s-a1b2c3 shop.example.com\nct qrst6723 137 s-wait01 own.example waiting\n",
        )
        .unwrap();
        let (out, rc) = go(&d.path(), rule, "owner", Some("sites"), &Fake);
        assert_eq!(rc, 0, "reason: sites_golive_rc");
        assert!(
            out.contains("golive own.example qrst6723 no\n")
                && !out.contains("golive shop.example.com"),
            "reason: sites_golive_waiting_only {out}"
        );
        let (out, _) = go(&d.path(), rule, "viewer", Some("sites"), &Fake);
        assert!(
            !out.contains("golive "),
            "reason: sites_golive_owner_only {out}"
        );
    }

    /// Own containers by code: status, one code, disk; no vmid, nothing of the other customer.
    #[test]
    fn a_customer_sees_its_own_containers_by_code_only() {
        let (d, rule) = tables();
        let (out, rc) = go(&d.path(), rule, "owner", Some("status"), &Fake);
        assert_eq!(
            (out.as_str(), rc),
            ("abcd2345 running\nqrst6723 stopped\n", 0)
        );
        let (out, rc) = go(&d.path(), rule, "viewer", Some("ct-status qrst6723"), &Fake);
        assert_eq!((out.as_str(), rc), ("qrst6723 stopped\n", 0));
        let (out, rc) = go(&d.path(), rule, "owner", Some("disk"), &Fake);
        assert_eq!(
            (out.as_str(), rc),
            ("abcd2345 101000 8000000\nqrst6723 137000 8000000\n", 0)
        );
        for cmd in ["status", "disk", "ct-status abcd2345"] {
            let (out, _) = go(&d.path(), rule, "owner", Some(cmd), &Fake);
            for leak in ["101", "137", "102", "zzzz7777", "other"] {
                assert!(
                    !out.split_whitespace().any(|w| w == leak),
                    "reason: leaked {leak} in {cmd}: {out}"
                );
            }
        }
    }

    /// The roster's `ssh` role is none of a host card's: a card that says it is answered nothing.
    #[test]
    fn a_card_with_the_ssh_role_is_refused_everything() {
        let (d, rule) = tables();
        std::fs::write(
            d.path().join("acmetrade.list"),
            "ct qrst6723 137 s-qrst67 wqrst6723.example.com\nplan 320000000000\n",
        )
        .unwrap();
        for ask in [
            "sites",
            "status",
            "plan",
            "disk",
            "ct-status qrst6723",
            "site-ops-targets",
        ] {
            let (out, _) = go(&d.path(), rule, "owner", Some(ask), &Fake);
            assert_ne!(out, "gate_refused\n", "reason: owner_may {ask}");
            let (out, rc) = go(&d.path(), rule, "ssh", Some(ask), &NeverAsked);
            assert_eq!((out.as_str(), rc), ("gate_refused\n", 2), "reason: {ask}");
        }
    }

    /// ebab8 11-30 甲 + Andy 23:0x (the plan tab): what the customer bought comes from the root-owned
    /// table only, through `plan`: the bytes, the term, how many sites; `none` for a line the table
    /// does not have (never a guess); `disk` carries no plan line any more; another customer's
    /// plan never shows.
    #[test]
    fn the_plan_answer_says_what_the_table_names() {
        let (d, rule) = tables();
        let t = d.path().join("acmetrade.list");
        std::fs::write(
            &t,
            "# 將能\nct abcd2345 101 s-abcd23 wabcd2345.example.com\nplan 320000000000\nterm 2027-11-30\nname pro\nmem 4294967296\ncpu 2000\nct qrst6723 137 s-qrst67 wqrst6723.example.com\n",
        )
        .unwrap();
        let (out, rc) = go(&d.path(), rule, "viewer", Some("plan"), &NeverAsked);
        assert_eq!(
            (out.as_str(), rc),
            (
                "plan 320000000000\nterm 2027-11-30\nsites 2\nname pro\nmem 4294967296\ncpu 2000\n",
                0
            ),
            "reason: plan_not_said"
        );
        let (out, rc) = go(&d.path(), rule, "viewer", Some("disk"), &Fake);
        assert_eq!(
            (out.as_str(), rc),
            ("abcd2345 101000 8000000\nqrst6723 137000 8000000\n", 0),
            "reason: plan_in_disk"
        );
        // another customer's plan never shows; this one without the lines says none
        std::fs::write(
            d.path().join("other.list"),
            "ct zzzz7777 102 s-zzzz77 wzzzz7777.example.com\nplan 999\nterm 2030-01-01\nname vip\nmem 1024\ncpu 500\n",
        )
        .unwrap();
        std::fs::write(&t, "ct abcd2345 101 s-abcd23 wabcd2345.example.com\n").unwrap();
        let (out, rc) = go(&d.path(), rule, "owner", Some("plan"), &NeverAsked);
        assert_eq!(
            (out.as_str(), rc),
            (
                "plan none\nterm none\nsites 1\nname none\nmem none\ncpu none\n",
                0
            ),
            "reason: plan_guessed"
        );
    }

    #[test]
    fn parse_mem_working_set_subtracts_inactive_file_cache() {
        let stat = "anon 158334976\nfile 906194944\ninactive_file 712343552\n";
        assert_eq!(
            parse_mem_working_set("1136656384\n", stat),
            Some(1136656384 - 712343552)
        );
        assert_eq!(
            parse_mem_working_set("100\n", "inactive_file 250\n"),
            Some(0)
        );
        assert_eq!(parse_mem_working_set("100\n", "anon 50\n"), None);
        assert_eq!(parse_mem_working_set("x\n", stat), None);
    }

    #[test]
    fn site_ops_targets_only_lists_the_owners_public_codes() {
        let (d, rule) = tables();
        std::fs::write(
            d.path().join("acmetrade.list"),
            "ct abcd2345 101 s-a1b2c3 shop.example.com\nct qrst6723 137 site12 blog.example.com\n",
        )
        .unwrap();
        std::fs::write(
            d.path().join("other.list"),
            "ct zzzz7777 102 s-zz9999 other.example.net\n",
        )
        .unwrap();
        let (out, rc) = go(
            &d.path(),
            rule,
            "owner",
            Some("site-ops-targets"),
            &NeverAsked,
        );
        assert_eq!(
            (out.as_str(), rc),
            (
                "site qrst6723 blog.example.com\nsite abcd2345 shop.example.com\n",
                0
            )
        );
        for role in ROLES.into_iter().filter(|role| *role != "owner") {
            let (out, rc) = go(&d.path(), rule, role, Some("site-ops-targets"), &NeverAsked);
            assert_eq!((out.as_str(), rc), ("gate_refused\n", 2));
        }
        let (out, rc) = go(
            &d.path(),
            rule,
            "owner",
            Some("site-ops-targets other"),
            &NeverAsked,
        );
        assert_eq!((out.as_str(), rc), ("gate_refused\n", 2));
    }

    #[test]
    fn site_ops_zones_refuses_without_a_trusted_policy_or_owner() {
        let (d, rule) = tables();
        std::fs::write(
            d.path().join("acmetrade.list"),
            "ct abcd2345 101 s-a1b2c3 shop.example.com\n",
        )
        .unwrap();
        for (role, cmd) in [
            ("owner", "site-ops-zones"),
            ("viewer", "site-ops-zones"),
            ("owner", "site-ops-zones different-customer"),
        ] {
            let (out, rc) = go(&d.path(), rule, role, Some(cmd), &NeverAsked);
            assert_eq!((out.as_str(), rc), ("gate_refused\n", 2));
        }
    }

    /// 3e53b REVIEW-D L2: with a policy the reader trusts, the owner gets the zone; the same
    /// file then refuses a viewer, a stray word and a tenant with no policy, so those refusals
    /// are the role and tenant checks, not an untrusted temp folder.
    #[test]
    fn site_ops_zones_gives_the_owner_its_zone_from_a_trusted_policy() {
        fn scratch_reader(p: &Path, _uid: u32, max: usize) -> Option<String> {
            let t = std::fs::read_to_string(p).ok()?;
            (t.len() <= max).then_some(t)
        }
        let (d, rule) = tables();
        let rule = TableRule {
            read_policy: scratch_reader,
            ..rule
        };
        let base = d.path().parent().unwrap().to_path_buf();
        let zones = base.join("site-create-zones");
        std::fs::create_dir_all(&zones).unwrap();
        std::fs::write(zones.join("acmetrade"), "sonar-inc.dev\n").unwrap();
        std::fs::write(
            d.path().join("acmetrade.list"),
            "ct abcd2345 101 s-a1b2c3 shop.example.com\n",
        )
        .unwrap();
        std::fs::write(
            d.path().join("other.list"),
            "ct zzzz7777 102 s-zz9999 other.example.net\n",
        )
        .unwrap();
        let (out, rc) = go(
            &d.path(),
            rule,
            "owner",
            Some("site-ops-zones"),
            &NeverAsked,
        );
        assert_eq!(
            (out.as_str(), rc),
            ("zone sonar-inc.dev\n", 0),
            "reason: owner_zone"
        );
        let refused = ("gate_refused\n", 2);
        for (role, cmd) in [
            ("viewer", "site-ops-zones"),
            ("owner", "site-ops-zones different-customer"),
        ] {
            let (out, rc) = go(&d.path(), rule, role, Some(cmd), &NeverAsked);
            assert_eq!((out.as_str(), rc), refused, "reason: {role} {cmd}");
        }
        let (out, rc) = run(
            "other",
            "owner",
            Some("site-ops-zones"),
            &d.path(),
            rule,
            &NeverAsked,
        );
        assert_eq!((out.as_str(), rc), refused, "reason: tenant_without_policy");
        let _ = std::fs::remove_dir_all(&zones);
    }

    /// F2 (DECISION-council-ez2scope §3; 6770f shapes §2): each site by its main domain, sorted by
    /// it, its state from the host; no code, vmid or site code; nothing of another customer.
    #[test]
    fn the_sites_answer_names_each_main_domain_and_state() {
        let (d, rule) = tables();
        std::fs::write(
            d.path().join("acmetrade.list"),
            "ct abcd2345 101 s-a1b2c3 shop.example.com\nct qrst6723 137 site12 blog.example.com\n",
        )
        .unwrap();
        std::fs::write(
            d.path().join("other.list"),
            "ct zzzz7777 102 s-zz9999 other.example.net\n",
        )
        .unwrap();
        let (out, rc) = go(&d.path(), rule, "viewer", Some("sites"), &Fake);
        assert_eq!(
            (out.as_str(), rc),
            (
                "site blog.example.com stopped\nsite shop.example.com running\n",
                0
            ),
            "reason: sites_answer"
        );
        for cmd in ["sites", "usage", "backup", "plan"] {
            let (out, _) = go(&d.path(), rule, "viewer", Some(cmd), &Fake);
            for leak in [
                "101",
                "137",
                "102",
                "abcd2345",
                "qrst6723",
                "zzzz7777",
                "other.example.net",
                "s-a1b2c3",
                "site12",
                "s-zz9999",
            ] {
                assert!(
                    !out.split_whitespace().any(|w| w == leak),
                    "reason: leaked {leak} in {cmd}: {out}"
                );
            }
        }
    }

    /// F3: three lines a site (disk / mem / cpu), sorted by domain; a part not read is `unknown`,
    /// never 0; no limit is `none`; every line within aibd's 80.
    #[test]
    fn the_usage_answer_has_three_lines_a_site_and_unknown_for_what_was_not_read() {
        let (d, rule) = tables();
        let (out, rc) = go(&d.path(), rule, "viewer", Some("usage"), &Fake);
        assert_eq!(
            (out.as_str(), rc),
            (
                "disk wabcd2345.example.com 101000 8000000\n\
                 mem wabcd2345.example.com 1010 4000000\n\
                 cpu wabcd2345.example.com 250 none\n\
                 disk wqrst6723.example.com 137000 8000000\n\
                 mem wqrst6723.example.com unknown unknown\n\
                 cpu wqrst6723.example.com unknown unknown\n",
                0
            ),
            "reason: usage_answer"
        );
        assert!(
            !out.split_whitespace().any(|w| w == "0"),
            "reason: zero_for_unknown {out}"
        );
        // the longest domain and 13-digit numbers stay within 80
        let long = format!("{}.example.com", "a".repeat(DOMAIN_MAX - 12));
        assert_eq!(long.len(), DOMAIN_MAX);
        let line = format!(
            "disk {long} {} {}",
            9_999_999_999_999u64, 9_999_999_999_999u64
        );
        assert!(line.len() <= 80, "reason: line_too_long {}", line.len());
    }

    /// F6a: the newest backup day of each site from the root-written state file; `none` when the
    /// file says so, `unknown` for a site not in it, a file too old, `unknown`, not kept safe or
    /// with one bad line (never an old date passed off as new).
    #[test]
    fn the_backup_answer_reads_the_fresh_state_file_only() {
        let (d, rule) = tables();
        let f = d.0.join("ez2").join("backup-last");
        let ask = || go(&d.path(), rule, "viewer", Some("backup"), &NeverAsked);
        let want = |a: &str, q: &str| {
            (
                format!("backup wabcd2345.example.com {a}\nbackup wqrst6723.example.com {q}\n"),
                0u8,
            )
        };
        assert_eq!(ask(), want("unknown", "unknown"), "reason: no_file");
        std::fs::write(&f, "ct 101 2026-11-29\nct 137 none\nct 102 2026-11-30\n").unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(ask(), want("2026-11-29", "none"), "reason: backup_answer");
        std::fs::write(&f, "ct 101 2026-11-29\n").unwrap();
        assert_eq!(ask(), want("2026-11-29", "unknown"), "reason: missing_site");
        for bad in [
            "unknown\n",
            "ct 101 2026-11-29\nct 101 2026-11-28\n",
            "ct 101 2026-11-31\n",
            "ct 101 yesterday\n",
            "ct 101 2026-11-29 extra\n",
        ] {
            std::fs::write(&f, bad).unwrap();
            assert_eq!(ask(), want("unknown", "unknown"), "{bad:?}");
        }
        std::fs::write(&f, "ct 101 2026-11-29\n").unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o666)).unwrap();
        assert_eq!(ask(), want("unknown", "unknown"), "reason: writable_book");
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(ask(), want("2026-11-29", "unknown"), "reason: book_back");
        // 3e53b M1: the folder or the one above it writable by others (the gate account could
        // swap the file in) ⇒ not read (asked of the book alone: here the tables share the
        // folder, and a loose table folder already refuses everything)
        let at = std::time::SystemTime::now();
        assert!(backup_book(&f, rule, at).is_some(), "reason: book_kept");
        for dir in [d.0.join("ez2"), d.0.clone()] {
            let was = std::fs::metadata(&dir).unwrap().permissions();
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
            let got = backup_book(&f, rule, at);
            std::fs::set_permissions(&dir, was).unwrap();
            assert!(got.is_none(), "reason: writable_state_dir {dir:?}");
        }
        assert_eq!(ask(), want("2026-11-29", "unknown"), "reason: dirs_back");
        let now = std::time::SystemTime::now();
        let old = now - std::time::Duration::from_secs(BACKUP_FRESH_SECS + 60);
        std::fs::File::options()
            .write(true)
            .open(&f)
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert_eq!(ask(), want("unknown", "unknown"), "reason: stale_book");
        assert!(backup_book(&f, rule, old + std::time::Duration::from_secs(60)).is_some());
    }

    /// F23–F25 (ebab8 23:27; 6770f): one site by its exact main domain answers state, use,
    /// versions and backup in at most 7 lines, no code / vmid / site code; a domain not in this
    /// customer's table, of another customer, or not exact is refused like any other word.
    #[test]
    fn the_site_answer_is_one_site_by_its_exact_main_domain() {
        let (d, rule) = tables();
        let st = d.0.join("ez2");
        let facts = st.join(FACTS_FILE);
        let book = st.join(BACKUP_FILE);
        std::fs::write(&facts, "ver 101 6.8.3 8.3.14\nver 137 unknown 8.2.1\n").unwrap();
        std::fs::write(&book, "ct 101 2026-11-29\n").unwrap();
        for f in [&facts, &book] {
            std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        let (out, rc) = go(
            &d.path(),
            rule,
            "viewer",
            Some("site wabcd2345.example.com"),
            &Fake,
        );
        assert_eq!(
            (out.as_str(), rc),
            (
                "site wabcd2345.example.com running\n\
                 disk wabcd2345.example.com 101000 8000000\n\
                 mem wabcd2345.example.com 1010 4000000\n\
                 cpu wabcd2345.example.com 250 none\n\
                 ver wabcd2345.example.com wp 6.8.3 php 8.3.14\n\
                 backup wabcd2345.example.com 2026-11-29\n",
                0
            ),
            "reason: site_answer"
        );
        assert!(out.lines().count() <= 7 && out.lines().all(|l| l.len() <= 80));
        let (out, _) = go(
            &d.path(),
            rule,
            "viewer",
            Some("site wqrst6723.example.com"),
            &Fake,
        );
        assert!(
            out.contains("ver wqrst6723.example.com wp unknown php 8.2.1\n")
                && out.contains("backup wqrst6723.example.com unknown\n"),
            "reason: site_unknowns {out}"
        );
        for leak in ["101", "abcd2345", "s-abcd23"] {
            assert!(
                !out.split_whitespace().any(|w| w == leak),
                "reason: leaked {leak}: {out}"
            );
        }
        let refused = (format!("{REFUSED}\n"), 2);
        for cmd in [
            "site wzzzz7777.example.com",
            "site nothere.example.com",
            "site WABCD2345.example.com",
            "site wabcd2345.example.com.",
            "site abcd2345",
            "site s-abcd23",
            "site",
            "site wabcd2345.example.com x",
        ] {
            assert_eq!(
                go(&d.path(), rule, "viewer", Some(cmd), &NeverAsked),
                refused,
                "reason: not_refused {cmd:?}"
            );
        }
        // a facts file not kept, stale, or with one bad line ⇒ every version unknown
        for bad in [
            "ver 101 6.8.3 8.3.14\nver 101 6.8.3 8.3.14\n",
            "ver 101 6.8 8.3.14-1\n",
            "ver 101 latest 8.3\n",
            "ver 101 6.8.3\n",
            "unknown\n",
            "ver 101 1.2.3.4.5 8.3\n",
        ] {
            std::fs::write(&facts, bad).unwrap();
            let (out, _) = go(
                &d.path(),
                rule,
                "viewer",
                Some("site wabcd2345.example.com"),
                &Fake,
            );
            assert!(
                out.contains("ver wabcd2345.example.com wp unknown php unknown\n"),
                "reason: bad_facts_taken {bad:?}: {out}"
            );
        }
        std::fs::write(&facts, "ver 101 6.8.3 8.3.14\n").unwrap();
        std::fs::set_permissions(&facts, std::fs::Permissions::from_mode(0o666)).unwrap();
        let (out, _) = go(
            &d.path(),
            rule,
            "viewer",
            Some("site wabcd2345.example.com"),
            &Fake,
        );
        assert!(
            out.contains("wp unknown php unknown"),
            "reason: writable_facts {out}"
        );
        std::fs::set_permissions(&facts, std::fs::Permissions::from_mode(0o644)).unwrap();
        let old =
            std::time::SystemTime::now() - std::time::Duration::from_secs(BACKUP_FRESH_SECS + 60);
        std::fs::File::options()
            .write(true)
            .open(&facts)
            .unwrap()
            .set_modified(old)
            .unwrap();
        let (out, _) = go(
            &d.path(),
            rule,
            "viewer",
            Some("site wabcd2345.example.com"),
            &Fake,
        );
        assert!(
            out.contains("wp unknown php unknown"),
            "reason: stale_facts {out}"
        );
        assert!(
            version_ok("6.8")
                && version_ok("8.3.14")
                && version_ok("1.2.3.400") // four parts; 400 keeps it from reading as an address
                && version_ok("10.20.3000")
        );
        assert!(!version_ok("10.20.30000"), "reason: version_over_10");
        let line = format!(
            "ver {} wp 10.20.3000 php 10.20.3000",
            "a".repeat(DOMAIN_MAX)
        );
        assert_eq!(line.len(), 80, "reason: ver_line_not_80");
        assert!(!version_ok("6") && !version_ok("6.") && !version_ok(&"1.".repeat(11)));
    }

    /// The cgroup v2 files, read into numbers; anything else is not read.
    #[test]
    fn the_cgroup_files_are_read_into_numbers_or_not_at_all() {
        assert_eq!(parse_mem_current("123456\n"), Some(123_456));
        for bad in ["", "-1", "12 34", "1e3", "max"] {
            assert_eq!(parse_mem_current(bad), None, "{bad:?}");
        }
        assert_eq!(parse_mem_max("max\n"), Some(None));
        assert_eq!(parse_mem_max("4294967296\n"), Some(Some(4_294_967_296)));
        assert_eq!(parse_mem_max("lots"), None);
        assert_eq!(parse_cpu_max("max 100000\n"), Some(None));
        assert_eq!(parse_cpu_max("200000 100000\n"), Some(Some(2000)));
        assert_eq!(parse_cpu_max("150000 100000"), Some(Some(1500)));
        for bad in ["", "200000", "200000 0", "x 100000", "1 2 3"] {
            assert_eq!(parse_cpu_max(bad), None, "{bad:?}");
        }
        let stat = "usage_usec 5000000\nuser_usec 3000000\nsystem_usec 2000000\n";
        assert_eq!(parse_cpu_usec(stat), Some(5_000_000));
        assert_eq!(parse_cpu_usec("user_usec 3\n"), None);
        assert_eq!(cpu_thousandths(5_000_000, 5_250_000, 1_000_000), Some(250));
        assert_eq!(cpu_thousandths(5_000_000, 7_000_000, 1_000_000), Some(2000));
        assert_eq!(cpu_thousandths(5, 4, 1_000_000), None);
        assert_eq!(cpu_thousandths(5, 6, 0), None);
    }

    /// ebab8 11-30 (6770f's sheet, `--dir`): root's read-only check names every table ok / bad /
    /// clash and fails when one is not ok or there is none; the host is never asked.
    #[test]
    fn check_tables_names_each_table_and_fails_on_one_bad() {
        let (d, rule) = tables();
        assert_eq!(
            check_tables(&d.path(), rule),
            ("acmetrade ok\nother ok\n".into(), 0),
            "reason: all_ok"
        );
        std::fs::write(
            d.path().join("other.list"),
            "ct zzzz7777 102 s-zzzz77 wzzzz7777.example.com\nplan 0\n",
        )
        .unwrap();
        assert_eq!(
            check_tables(&d.path(), rule),
            ("acmetrade clash\nother bad\n".into(), 1),
            "reason: bad_not_named"
        );
        // a shared domain makes both clash
        std::fs::write(
            d.path().join("other.list"),
            "ct zzzz7777 102 s-zz9999 shop.example.com\n",
        )
        .unwrap();
        std::fs::write(
            d.path().join("acmetrade.list"),
            "ct abcd2345 101 s-a1b2c3 shop.example.com\n",
        )
        .unwrap();
        assert_eq!(
            check_tables(&d.path(), rule),
            ("acmetrade clash\nother clash\n".into(), 1),
            "reason: shared_domain_ok"
        );
        std::fs::write(
            d.path().join("Bad Name.list"),
            "ct cccc2222 120 s-cccc22 wcccc2222.example.com\n",
        )
        .unwrap();
        let (out, rc) = check_tables(&d.path(), rule);
        assert!(
            out.starts_with("name_of_8_bytes bad\n"),
            "reason: odd_name_shown {out}"
        );
        assert_eq!(rc, 1);
        let empty = tables();
        for f in ["acmetrade.list", "other.list"] {
            std::fs::remove_file(empty.0.path().join(f)).unwrap();
        }
        assert_eq!(
            check_tables(&empty.0.path(), empty.1),
            ("no_tables\n".into(), 1),
            "reason: none_is_ok"
        );
    }

    /// 90856's receipts (ebab8 11-30): `--try` answers from fake tables kept by their folder's
    /// owner, the host never asked (container parts `unknown`), the same refusals.
    #[test]
    fn try_answers_from_fake_tables_without_the_host() {
        let (d, _) = tables();
        std::fs::write(
            d.path().join("acmetrade.list"),
            "ct abcd2345 101 s-a1b2c3 shop.example.com\nterm 2028-11-11\n",
        )
        .unwrap();
        assert_eq!(
            try_on(&d.path(), "acmetrade", "viewer", "plan"),
            (
                "plan none\nterm 2028-11-11\nsites 1\nname none\nmem none\ncpu none\n".into(),
                0
            ),
            "reason: try_plan"
        );
        assert_eq!(
            try_on(&d.path(), "acmetrade", "viewer", "sites"),
            ("site shop.example.com unknown\n".into(), 0),
            "reason: try_sites"
        );
        assert_eq!(
            try_on(&d.path(), "acmetrade", "viewer", "plan x"),
            (format!("{REFUSED}\n"), 2),
            "reason: try_refuses_alike"
        );
        assert_eq!(
            try_on(&d.path().join("nope"), "acmetrade", "viewer", "plan"),
            (format!("{REFUSED}\n"), 2),
            "reason: try_no_dir"
        );
    }

    #[test]
    fn another_customers_code_answers_like_one_that_does_not_exist() {
        let (d, rule) = tables();
        let theirs = go(
            &d.path(),
            rule,
            "owner",
            Some("ct-status zzzz7777"),
            &NeverAsked,
        );
        let none = go(
            &d.path(),
            rule,
            "owner",
            Some("ct-status aaaa2222"),
            &NeverAsked,
        );
        assert_eq!(theirs, none, "reason: other_customer_distinguishable");
        assert_eq!(theirs, (format!("{REFUSED}\n"), 2));
        for cmd in [
            "ct-status 102",
            "ct-status abcd2345 qrst6723",
            "ct-status  abcd2345",
            "ct-status abcd*",
            "status --all",
            "status; id",
            "status && id",
            "disk 102",
            "sites abcd2345",
            "usage abcd2345",
            "plan 1",
            "backup abcd2345",
            "sites wabcd2345.example.com",
            "site  wabcd2345.example.com",
            "SITES",
            "pct list",
            "bash",
            "",
            "STATUS",
        ] {
            assert_eq!(
                go(&d.path(), rule, "owner", Some(cmd), &NeverAsked),
                theirs,
                "reason: not_refused_alike {cmd:?}"
            );
        }
        assert_eq!(
            go(&d.path(), rule, "owner", None, &NeverAsked),
            theirs,
            "reason: shell"
        );
    }

    /// M3: a role not in the Ez2.PAGE table is refused; customer names are a closed shape.
    #[test]
    fn an_unknown_role_or_customer_name_is_refused() {
        let (d, rule) = tables();
        let r = (format!("{REFUSED}\n"), 2);
        for role in ["root", "Owner", "", "owner "] {
            assert_eq!(
                go(&d.path(), rule, role, Some("status"), &NeverAsked),
                r,
                "{role:?}"
            );
        }
        for c in [
            "./other",
            "../stray",
            "../other",
            "acmetrade/../other",
            "ACMETRADE",
            "",
            "-x",
            "nobody",
        ] {
            assert_eq!(
                run(c, "owner", Some("status"), &d.path(), rule, &NeverAsked),
                r,
                "{c:?}"
            );
        }
    }

    /// 90856 13: a table not root's, writable by others, a link, or one bad line ⇒ everything
    /// refused, not everything allowed.
    #[test]
    fn a_table_not_kept_safe_refuses_everything() {
        let r = (format!("{REFUSED}\n"), 2);
        let (d, rule) = tables();
        let wrong = TableRule {
            owner_uid: rule.owner_uid.wrapping_add(1),
            ..rule
        };
        assert_eq!(
            go(&d.path(), wrong, "owner", Some("status"), &NeverAsked),
            r,
            "reason: owner_unchecked"
        );
        let t = d.path().join("acmetrade.list");
        std::fs::set_permissions(&t, std::fs::Permissions::from_mode(0o666)).unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
            r,
            "reason: writable_table"
        );
        std::fs::set_permissions(&t, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::set_permissions(d.path(), std::fs::Permissions::from_mode(0o777)).unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
            r,
            "reason: writable_dir"
        );
        std::fs::set_permissions(d.path(), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::set_permissions(d.0.join("ez2"), std::fs::Permissions::from_mode(0o777)).unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
            r,
            "reason: writable_parent"
        );
        std::fs::set_permissions(d.0.join("ez2"), std::fs::Permissions::from_mode(0o755)).unwrap();
        for bad in [
            "ct abcd2345 101 s-abcd23 wabcd2345.example.com\nct ABCD2345 102\n",
            "ct abcd2345 101 s-abcd23 wabcd2345.example.com\nct abcd2345 102 s-efgh23 wefgh2345.example.com\n",
            "ct abcd2345 101 s-abcd23 wabcd2345.example.com\nct efgh2345 101 s-efgh23 wefgh2345.example.com\n",
            "ct abcd2345 0 s-abcd23 wabcd2345.example.com\n",
            "ct abcd2345 101 extra\n",
            "ct abcd2345 -1\n",
            // the plan line: one at most, plain digits above 0, nothing more on the line
            "ct abcd2345 101 s-abcd23 wabcd2345.example.com\nplan 1000\nplan 1000\n",
            "ct abcd2345 101 s-abcd23 wabcd2345.example.com\nplan 0\n",
            "ct abcd2345 101 s-abcd23 wabcd2345.example.com\nplan +1000\n",
            "ct abcd2345 101 s-abcd23 wabcd2345.example.com\nplan 1e3\n",
            "ct abcd2345 101 s-abcd23 wabcd2345.example.com\nplan 1000 2000\n",
            "ct abcd2345 101 s-abcd23 wabcd2345.example.com\nplan\n",
            "ct abcd2345 101 s-abcd23 wabcd2345.example.com\nplan 18446744073709551616\n",
            // one shape only: the old three words, the site and its main domain each of its
            // shape, once
            "ct abcd2345 101\n",
            "ct abcd2345 101 site shop.example.com\n",
            "ct abcd2345 101 site1234 shop.example.com\n",
            "ct abcd2345 101 sitex shop.example.com\n",
            "ct abcd2345 101 s-a1b2c3\n",
            "ct abcd2345 101 s-a1b2c3 shop.example.com extra\n",
            "ct abcd2345 101 a1b2c3 shop.example.com\n",
            "ct abcd2345 101 s_a1b2c3 shop.example.com\n",
            "ct abcd2345 101 s-A1B2C3 shop.example.com\n",
            "ct abcd2345 101 s-a1b2c shop.example.com\n",
            "ct abcd2345 101 s-a1b2c3 Shop.example.com\n",
            "ct abcd2345 101 s-a1b2c3 localhost\n",
            // 3e53b L1: an address's shape is not a domain (the last label needs a letter)
            "ct abcd2345 101 s-a1b2c3 10.0.3.5\n",
            "ct abcd2345 101 s-a1b2c3 shop.example.123\n",
            "ct abcd2345 101 s-a1b2c3 -shop.example.com\n",
            "ct abcd2345 101 s-a1b2c3 shop-.example.com\n",
            "ct abcd2345 101 s-a1b2c3 shop..example.com\n",
            "ct abcd2345 101 s-a1b2c3 shop.example.com.\n",
            "ct abcd2345 101 s-a1b2c3 shop_x.example.com\n",
            "ct abcd2345 101 s-a1b2c3 192.0.2.1/x\n",
            "ct abcd2345 101 s-a1b2c3 shop.example.com\nct qrst6723 137 s-a1b2c3 two.example.com\n",
            "ct abcd2345 101 s-a1b2c3 shop.example.com\nct qrst6723 137 s-d4e5f6 shop.example.com\n",
            // the term: one, a real date
            "ct abcd2345 101 s-abcd23 wabcd2345.example.com\nterm 2027-11-30\nterm 2027-11-30\n",
            "ct abcd2345 101 s-abcd23 wabcd2345.example.com\nterm 2027-02-29\n",
            "ct abcd2345 101 s-abcd23 wabcd2345.example.com\nterm 2027-13-01\n",
            "ct abcd2345 101 s-abcd23 wabcd2345.example.com\nterm 2027-11-31\n",
            "ct abcd2345 101 s-abcd23 wabcd2345.example.com\nterm 27-11-30\n",
            "ct abcd2345 101 s-abcd23 wabcd2345.example.com\nterm 2027/11/30\n",
            "ct abcd2345 101 s-abcd23 wabcd2345.example.com\nterm 2027-1-30\n",
            "ct abcd2345 101 s-abcd23 wabcd2345.example.com\nterm\n",
        ] {
            std::fs::write(&t, bad).unwrap();
            assert_eq!(
                go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
                r,
                "{bad:?}"
            );
        }
        let long_label = format!("ct abcd2345 101 s-a1b2c3 {}.com\n", "a".repeat(64));
        let long_name = format!("ct abcd2345 101 s-a1b2c3 {}com\n", "abcdefghi.".repeat(26));
        for bad in [long_label, long_name] {
            std::fs::write(&t, &bad).unwrap();
            assert_eq!(
                go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
                r,
                "{bad:?}"
            );
        }
        // the edges that are good: a domain of DOMAIN_MAX, a leap day, an xn-- name, `site` + 3
        // digits; one more letter is refused
        let at_max = format!("{}.xn--fiqs8s", "a".repeat(DOMAIN_MAX - 11));
        assert_eq!(at_max.len(), DOMAIN_MAX);
        std::fs::write(
            &t,
            format!("ct abcd2345 101 site123 {at_max}\nterm 2028-02-29\n"),
        )
        .unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &Fake).1,
            0,
            "reason: good_edges_refused"
        );
        std::fs::write(&t, format!("ct abcd2345 101 site123 a{at_max}\n")).unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
            r,
            "reason: domain_over_max"
        );
        // M2: the same vmid (or code) in another customer's table ⇒ both refused; another table not
        // kept safe ⇒ refused too
        let o = d.path().join("other.list");
        std::fs::write(&t, "ct abcd2345 101 s-abcd23 wabcd2345.example.com\n").unwrap();
        std::fs::write(&o, "ct zzzz7777 101 s-zzzz77 wzzzz7777.example.com\n").unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
            r,
            "reason: shared_vmid"
        );
        std::fs::write(&o, "ct abcd2345 102 s-zzzz77 wzzzz7777.example.com\n").unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
            r,
            "reason: shared_code"
        );
        std::fs::write(&t, "ct abcd2345 101 s-a1b2c3 shop.example.com\n").unwrap();
        std::fs::write(&o, "ct zzzz7777 102 s-zz9999 shop.example.com\n").unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
            r,
            "reason: shared_domain"
        );
        // 3e53b M1: an own domain waited on (or lost) by one side holds nothing across
        // tables; live on both sides still does; a sixth word other than those = bad line
        for (mine, theirs, ok) in [
            ("", " waiting", true),
            (" waiting", " waiting", true),
            (" waiting", " lost", true),
            (" lost", "", true),
            ("", "", false),
            (" waited", "", false),
            (" waiting extra", "", false),
        ] {
            std::fs::write(
                &t,
                format!("ct abcd2345 101 s-a1b2c3 shop.example.com{mine}\n"),
            )
            .unwrap();
            std::fs::write(
                &o,
                format!("ct zzzz7777 102 s-zz9999 shop.example.com{theirs}\n"),
            )
            .unwrap();
            let rc = go(&d.path(), rule, "owner", Some("status"), &Fake).1;
            assert_eq!(rc == 0, ok, "reason: m1_mark_cross {mine:?} {theirs:?}");
        }
        // within one table a name is listed once, whatever its mark
        std::fs::write(
            &t,
            "ct abcd2345 101 s-a1b2c3 shop.example.com waiting\nct abcd2346 103 s-a1b2c4 shop.example.com lost\n",
        )
        .unwrap();
        std::fs::write(&o, "ct zzzz7777 102 s-zz9999 other.example.net\n").unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
            r,
            "reason: m1_same_table_twice"
        );
        std::fs::write(&t, "ct abcd2345 101 s-a1b2c3 shop.example.com\n").unwrap();
        std::fs::write(&o, "ct zzzz7777 102 s-a1b2c3 other.example.net\n").unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
            r,
            "reason: shared_site"
        );
        std::fs::write(&t, "ct abcd2345 101 s-abcd23 wabcd2345.example.com\n").unwrap();
        std::fs::write(&o, "ct zzzz7777 102 s-zzzz77 wzzzz7777.example.com\n").unwrap();
        assert_eq!(go(&d.path(), rule, "owner", Some("status"), &Fake).1, 0);
        std::fs::set_permissions(&o, std::fs::Permissions::from_mode(0o666)).unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
            r,
            "reason: unsafe_other_table"
        );
        std::fs::set_permissions(&o, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::remove_file(&t).unwrap();
        std::os::unix::fs::symlink(d.0.join("ez2").join("stray.list"), &t).unwrap();
        assert_eq!(
            go(&d.path(), rule, "owner", Some("status"), &NeverAsked),
            r,
            "reason: link_followed"
        );
    }

    #[test]
    fn the_host_text_is_read_into_a_word_and_numbers() {
        assert_eq!(
            parse_status("status: running\n").as_deref(),
            Some("running")
        );
        assert_eq!(parse_status("nothing\n"), None);
        let df = "MP     Volume                    Size   Used  Avail  Use% Path\nrootfs local-lvm:vm-101-disk-0  7.8G   1.5G   5.9G  0.2  /\n";
        let (used, size) = parse_df(df).unwrap();
        assert_eq!(
            (used, size),
            (
                (1.5 * f64::from(1u32 << 30)) as u64,
                (7.8 * f64::from(1u32 << 30)) as u64
            )
        );
        assert_eq!(word("running; rm -rf /"), "runningrm-rf");
        assert!(args(&[
            "--customer".into(),
            "a".into(),
            "--role".into(),
            "owner".into()
        ])
        .is_some());
        assert!(args(&["--customer".into(), "a".into()]).is_none());
        // 3e53b --try (b): the forced command never takes the fake-table way in, nor more words
        let s = |v: &[&str]| v.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        assert!(
            args(&s(&["--try", "/d", "a", "owner"])).is_none(),
            "reason: try_word"
        );
        assert!(
            args(&s(&["--customer", "a", "--role", "owner", "--try"])).is_none(),
            "reason: five_words"
        );
        assert!(
            args(&s(&["--role", "owner", "--customer", "a"])).is_none(),
            "reason: order"
        );
    }

    /// A throwaway ed25519 public key made for this test (`ssh-keygen -t ed25519`), and what
    /// `ssh-keygen -lf` printed for it.
    const PUB: &str = "AAAAC3NzaC1lZDI1NTE5AAAAIPW6J+8Kcb9DzDq2/Eg9cOruVAEpknSGP4ysyp2Fw9q3";
    const PUB_FP: &str = "SHA256:sqlUBlszRbNDfRRIBI+AqbmDIau0LLiDAgQqRWVnHYg";

    fn b64(b: &[u8]) -> String {
        let t = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut o = String::new();
        for ch in b.chunks(3) {
            let v = u32::from(ch[0]) << 16
                | u32::from(*ch.get(1).unwrap_or(&0)) << 8
                | u32::from(*ch.get(2).unwrap_or(&0));
            for i in 0..4 {
                o.push(if i <= ch.len() {
                    t[(v >> (18 - 6 * i) & 63) as usize] as char
                } else {
                    '='
                });
            }
        }
        o
    }

    /// A certificate laid out as PROTOCOL.certkeys (the signature is not checked here: sshd did that).
    fn cert_blob(id: &str, serial: u64, pk: &[u8], ca: &[u8]) -> Vec<u8> {
        let mut b = Vec::new();
        let put = |b: &mut Vec<u8>, x: &[u8]| {
            b.extend_from_slice(&(x.len() as u32).to_be_bytes());
            b.extend_from_slice(x);
        };
        put(&mut b, b"ssh-ed25519-cert-v01@openssh.com");
        put(&mut b, &[7u8; 32]);
        put(&mut b, pk);
        b.extend_from_slice(&serial.to_be_bytes());
        b.extend_from_slice(&1u32.to_be_bytes());
        put(&mut b, id.as_bytes());
        put(&mut b, b"\0\0\0\x13ez2:acmetrade:owner");
        b.extend_from_slice(&[0, 0, 0, 0, 0x60, 0, 0, 0, 0, 0, 0, 0, 0x7f, 0, 0, 0]);
        put(&mut b, b"");
        put(&mut b, b"");
        put(&mut b, b"");
        put(&mut b, ca);
        put(&mut b, &[1u8; 83]);
        b
    }

    fn auth(blob: &[u8]) -> String {
        format!("publickey ssh-ed25519-cert-v01@openssh.com {}\n", b64(blob))
    }

    #[test]
    fn the_certificate_sshd_accepted_is_read_from_the_auth_file() {
        let real = b64_decode(PUB).unwrap();
        let pk = &real[real.len() - 32..];
        let c = cert_of(&auth(&cert_blob("ez2s-0123456789abcdef-k1", 41, pk, &real))).unwrap();
        assert_eq!(
            c,
            Cert {
                key_id: "ez2s-0123456789abcdef-k1".into(),
                serial: 41,
                key_fp: PUB_FP.into(),
                ca_fp: PUB_FP.into(),
                valid_after: 0x6000_0000,
                valid_before: 0x7f00_0000,
                principals: vec!["ez2:acmetrade:owner".into()],
                ca_line: format!("ssh-ed25519 {PUB}"),
            },
            "reason: certificate_fields"
        );
        let odd = cert_of(&auth(&cert_blob("a b;$(x)", 1, &[3u8; 32], &real))).unwrap();
        assert_eq!((odd.key_id.as_str(), odd.serial), ("abx", 1));
        assert_ne!(odd.key_fp, PUB_FP);
        let whole = cert_blob("k", 1, pk, &real);
        assert_eq!(
            cert_of(&auth(&whole[..whole.len() - 90])),
            None,
            "reason: cut_short"
        );
        assert_eq!(cert_of(&auth(&cert_blob("k", 1, &[3u8; 31], &real))), None);
        assert_eq!(cert_of("publickey ssh-ed25519 AAAA\n"), None);
        assert_eq!(
            cert_of("publickey ssh-ed25519-cert-v01@openssh.com AAAA\n"),
            None
        );
    }

    #[test]
    fn only_a_key_id_carrying_a_serial_code_has_one() {
        assert_eq!(
            serial_code("ez2s-0123456789abcdef-k1"),
            Some("0123456789abcdef")
        );
        for bad in [
            "ez2s-0123456789abcdef",
            "ez2s-0123456789ABCDEF-k",
            "ez2s-0123456789abcde-k",
            "ez2s-0123456789abcdefa-k",
            "ez2-0123456789abcdef-k",
            "ez2s-../../etc/passwd-k",
            "",
        ] {
            assert_eq!(serial_code(bad), None, "reason: {bad}");
        }
    }

    fn key(n: u8) -> String {
        fingerprint(&[n])
    }

    fn cert(id: &str, k: u8) -> Cert {
        Cert {
            key_id: id.into(),
            serial: 7,
            key_fp: key(k),
            ca_fp: key(200),
            valid_after: 1_000,
            valid_before: 1_000 + 7 * 86_400,
            principals: Vec::new(),
            ca_line: String::new(),
        }
    }

    /// `<base>/lib/serials`, both 0700 and owned by the test's user, like
    /// `/var/lib/ez2-host-gate/serials` owned by the gate's account.
    fn book(d: &Dir) -> (std::path::PathBuf, u32) {
        let s = d.0.join("lib").join("serials");
        std::fs::create_dir_all(&s).unwrap();
        for p in [d.0.join("lib"), s.clone()] {
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        (s, std::fs::metadata(&d.0).unwrap().uid())
    }

    /// Site-op words route only to `site_op`, and with no dispatch place wired, no serial, or a
    /// role other than owner, every one is the same plain refusal.
    #[test]
    fn site_op_words_refuse_without_dispatch_serial_or_owner() {
        assert!(
            is_site_op("site-plan create a.sonar-inc.dev"),
            "reason: plan_routes"
        );
        assert!(is_site_op("site-apply {}"), "reason: apply_routes");
        assert!(is_site_op("site-op-status x"), "reason: status_routes");
        assert!(is_site_op("site-push-put a b 1"), "reason: push_put_routes");
        assert!(
            is_site_op("stage-push-apply {}"),
            "reason: stage_apply_routes"
        );
        assert!(
            !is_site_op("site-push-putx a b 1"),
            "reason: push_put_needs_space"
        );
        assert!(
            !is_site_op("site-planx create a"),
            "reason: prefix_needs_space"
        );
        assert!(!is_site_op("status"), "reason: other_word");
        let (d, rule) = tables();
        let (s, uid) = book(&d);
        let p = d.path();
        let at = Place {
            ops: None,
            push: None,
            root: &Yes,
            tables: &p,
            state: &p,
            rule,
            serials: Serials {
                dir: &s,
                owner_uid: uid,
                bind_new: true,
            },
        };
        let r = format!("{REFUSED}\n");
        for (role, serial) in [
            ("owner", Some(CODE)),
            ("owner", None),
            ("viewer", Some(CODE)),
        ] {
            for c in [
                "site-plan create a.sonar-inc.dev",
                "site-apply {}",
                "site-op-status x",
                "site-push-put cdefghij 00 1",
                "site-plan push cdefghij plugin a 00",
                "stage-push-apply {}",
            ] {
                let (out, rc, audit) = site_op("acmetrade", role, c, serial, at, c.len(), "");
                assert_eq!(
                    (out.as_str(), rc),
                    (r.as_str(), 2),
                    "reason: refused {role} {c}"
                );
                assert_eq!(audit.action, "refused", "reason: audit_refused {role} {c}");
            }
        }
    }

    /// IFACE-site-push r1: with a full place the gate's own words reach the stage and the plan;
    /// closed without root's v2 switch, a site without root's stage marker is refused, then the
    /// same words go through.
    #[test]
    fn site_push_words_reach_the_stage_and_the_plan() {
        use sha2::Digest;
        let (d, rule) = tables();
        let (s, uid) = book(&d);
        let p = d.path();
        let base = d.0.join("push");
        for sub in [
            "store/plans",
            "store/consumed",
            "store/ops",
            "results",
            "etc/stage-sites",
            "stage",
        ] {
            std::fs::create_dir_all(base.join(sub)).unwrap();
        }
        for sub in [
            "",
            "store",
            "store/plans",
            "store/consumed",
            "store/ops",
            "results",
            "etc",
            "etc/stage-sites",
            "stage",
        ] {
            std::fs::set_permissions(base.join(sub), std::fs::Permissions::from_mode(0o700))
                .unwrap();
        }
        fn policy(p: &Path, _: u32, max: usize) -> Option<String> {
            std::fs::read_to_string(p).ok().filter(|t| t.len() <= max)
        }
        struct NoWorker;
        impl crate::site_operation_dispatch::Worker for NoWorker {
            fn start(&self, _: &str) -> Result<(), ()> {
                Err(())
            }
        }
        let (store, results, etc, stage) = (
            base.join("store"),
            base.join("results"),
            base.join("etc"),
            base.join("stage"),
        );
        let (v1, v2) = (etc.join("v1-on"), etc.join("v2-on"));
        let op_place = crate::site_operation_dispatch::OpPlace {
            store: &store,
            results: &results,
            etc: &etc,
            enabled: &v1,
            root_uid: uid,
            store_uid: uid,
            read_policy: policy,
        };
        let pkg = b"abc";
        let sha = crate::site_operation_dispatch::hex(&sha2::Sha256::digest(pkg));
        let input = std::cell::RefCell::new(&pkg[..]);
        let at = Place {
            ops: Some((op_place, &NoWorker)),
            push: Some(Push {
                stage: crate::site_push_stage::Stage { dir: &stage, uid },
                enabled: &v2,
                input: &input,
            }),
            root: &Yes,
            tables: &p,
            state: &p,
            rule,
            serials: Serials {
                dir: &s,
                owner_uid: uid,
                bind_new: true,
            },
        };
        let run = |c: &str| site_op("acmetrade", "owner", c, Some(CODE), at, c.len(), "");
        let put = format!("site-push-put abcd2345 {sha} 3");
        assert_eq!(
            run(&put).0,
            format!("{REFUSED}\ncode push_ops_closed\n"),
            "reason: gate_put_closed"
        );
        std::fs::write(&v2, "on\n").unwrap();
        let (out, rc, _) = run(&put);
        assert_eq!(rc, 0, "reason: gate_put {out}");
        let id = out.lines().next().unwrap()["put_id ".len()..].to_owned();
        let plan = format!("site-plan push abcd2345 plugin a {id}");
        assert_eq!(
            run(&plan).0,
            format!("{REFUSED}\ncode push_live_refused\n"),
            "reason: gate_plan_no_marker"
        );
        std::fs::write(etc.join("stage-sites/abcd2345"), "guard yes\n").unwrap();
        let (out, rc, _) = run(&plan);
        assert_eq!(rc, 0, "reason: gate_plan_push {out}");
        assert!(
            out.contains("\naction push\ntarget abcd2345\n"),
            "reason: gate_plan_answer {out}"
        );
        // the plan applied with no signature: the record is written, this test's worker does not
        // start, so the answer stops at needs_recovery (the same words as site-apply's)
        let plan_id = out.lines().next().unwrap()["plan_id ".len()..].to_owned();
        let apply = format!("stage-push-apply {{\"plan_id\":\"{plan_id}\"}}");
        let (out, rc, _) = run(&apply);
        assert_eq!(rc, 0, "reason: gate_stage_apply {out}");
        assert!(
            out.ends_with(" needs_recovery\ncode worker_not_started\n"),
            "reason: gate_stage_apply_answer {out}"
        );
        // site-apply does not take a push plan (its format is v1's only)
        let signed = format!("site-apply {{\"plan_id\":\"{plan_id}\",\"signature\":\"MEUCIQ==\"}}");
        assert_eq!(
            run(&signed).0,
            format!("{REFUSED}\n"),
            "reason: site_apply_takes_push"
        );
        // another tenant's site is not this owner's to push to
        let other = format!("site-plan push zzzz7777 plugin a {id}");
        assert_eq!(
            run(&other).0,
            format!("{REFUSED}\ncode site_not_yours\n"),
            "reason: gate_plan_other_tenant"
        );
        // the marker is the asked site's own: another own site without one is still live
        let second = format!("site-plan push qrst6723 plugin a {id}");
        assert_eq!(
            run(&second).0,
            format!("{REFUSED}\ncode push_live_refused\n"),
            "reason: gate_plan_marker_per_site"
        );
        // root's ledger through the gate: the list, and an undo plan of the last push only
        let list = include_str!("../fixtures/site-ops/push-list.txt");
        std::fs::create_dir_all(p.join("site-pushes/abcd2345")).unwrap();
        std::fs::write(p.join("site-pushes/abcd2345/ledger"), list).unwrap();
        let (out, rc, _) = run("site-push-list abcd2345");
        assert_eq!((out.as_str(), rc), (list, 0), "reason: gate_push_list");
        assert_eq!(
            run("site-push-list zzzz7777").0,
            format!("{REFUSED}\ncode site_not_yours\n"),
            "reason: gate_push_list_other"
        );
        assert_eq!(
            run("site-push-list qrst6723").0,
            "",
            "reason: gate_push_list_none"
        );
        let (out, rc, _) = run("site-plan push-undo abcd2345 fedcba9876543210fedcba9876543210");
        assert_eq!(rc, 0, "reason: gate_plan_undo {out}");
        assert!(
            out.contains("\naction push-undo\ntarget abcd2345\n")
                && out.contains("\npushed_at 20261208t013059z\n"),
            "reason: gate_plan_undo_answer {out}"
        );
        assert_eq!(
            run("site-plan push-undo abcd2345 0123456789abcdef0123456789abcdef").0,
            format!("{REFUSED}\ncode push_not_latest\n"),
            "reason: gate_plan_undo_latest"
        );
        // a put for another tenant's site
        let theirs = format!("site-push-put zzzz7777 {sha} 3");
        assert_eq!(
            run(&theirs).0,
            format!("{REFUSED}\ncode site_not_yours\n"),
            "reason: gate_put_other_tenant"
        );
        // root's v2 switch gone: planning is closed again
        std::fs::remove_file(&v2).unwrap();
        assert_eq!(
            run(&plan).0,
            format!("{REFUSED}\ncode push_ops_closed\n"),
            "reason: gate_plan_closed"
        );
    }

    const CODE: &str = "0123456789abcdef";

    /// Root's answer as told, and what it was asked.
    struct Says(Option<(String, u8)>, std::cell::RefCell<Vec<String>>);
    impl Root for Says {
        fn ask(&self, text: &str) -> Option<(String, u8)> {
            self.1.borrow_mut().push(text.to_owned());
            self.0.clone()
        }
    }

    /// An input nobody may read.
    struct NoInput;
    impl std::io::Read for NoInput {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            panic!("reason: input_read_before_root")
        }
    }

    /// DESIGN-gate-roster r5 §3: root is asked about every line first; without its word nothing
    /// is asked of the host, nothing of the input is read, and the answer is the one refusal.
    #[test]
    fn nothing_is_answered_without_roots_word() {
        let (d, rule) = tables();
        let (s, uid) = book(&d);
        let p = d.path();
        std::fs::write(s.join(CODE), format!("{}\n", key(1))).unwrap();
        std::fs::set_permissions(s.join(CODE), std::fs::Permissions::from_mode(0o600)).unwrap();
        let c = cert("ez2s-0123456789abcdef-a", 1);
        let input = std::cell::RefCell::new(NoInput);
        let run = |root: &Says, line: &str, c: &Cert| {
            let at = Place {
                ops: None,
                push: Some(Push {
                    stage: crate::site_push_stage::Stage { dir: &p, uid },
                    enabled: &p,
                    input: &input,
                }),
                root,
                tables: &p,
                state: &p,
                rule,
                serials: Serials {
                    dir: &s,
                    owner_uid: uid,
                    bind_new: false,
                },
            };
            let mut lines: Vec<String> = Vec::new();
            let mut log = |l: &str| {
                lines.push(l.to_owned());
                true
            };
            let pct: &dyn Pct =
                if line == "status" && root.0.as_ref().is_some_and(|s| s.0 == "card_ok\n") {
                    &Fake
                } else {
                    &NeverAsked
                };
            let out = serve("acmetrade", "owner", Some(line), Some(c), at, pct, &mut log);
            (out, lines.join("|"))
        };
        let says = |a: Option<(&str, u8)>| {
            Says(
                a.map(|(o, r)| (o.to_owned(), r)),
                std::cell::RefCell::default(),
            )
        };
        let no = (format!("{REFUSED}\n"), 2);
        for answer in [
            None,
            Some(("", 1)),
            Some(("gate_refused\n", 2)),
            Some(("card_okay\n", 0)),
            Some(("card_ok", 0)),
        ] {
            for line in [
                "status",
                "card",
                "entry sites",
                "site-push-put abcd2345 00 1",
            ] {
                let (out, log) = run(&says(answer), line, &c);
                assert_eq!(out, no, "reason: {answer:?} {line}");
                assert!(
                    log.contains("bind=card_refused action=refused"),
                    "reason: {log}"
                );
            }
        }
        let yes = says(Some(("card_ok\n", 0)));
        assert_eq!(run(&yes, "status", &c).0 .1, 0, "reason: let_through");
        assert_eq!(
            yes.1.borrow()[..],
            [format!(
                "{CODE} {} {} {} acmetrade owner\nstatus\n",
                c.key_fp, c.ca_fp, c.valid_before
            )],
            "reason: what_root_is_told"
        );
        // root's own answers come back whole, with its code
        let said = says(Some(("card_ok\nline 1\nline 2\n", 3)));
        assert_eq!(
            run(&said, "entry sites", &c).0,
            ("line 1\nline 2\n".to_owned(), 3)
        );
        for line in ["ssh-users", "ssh-log", "ssh-connect abcd2345"] {
            let (out, _) = run(&said, line, &c);
            assert_eq!(out, ("line 1\nline 2\n".to_owned(), 3), "reason: {line}");
        }
        // a key the book does not know, and a line that is two: root is not even asked
        let quiet = says(Some(("card_ok\n", 0)));
        assert_eq!(
            run(&quiet, "status", &cert("ez2s-0123456789abcdef-a", 2)).0,
            no
        );
        assert_eq!(run(&quiet, "entry sites\nstatus", &c).0, no);
        assert!(quiet.1.borrow().is_empty(), "reason: asked_for_nothing");
    }

    /// Design 3pass §2 (D): the first key to log in with a serial keeps it; another key with the same
    /// serial is refused before anything is asked; no serial code ⇒ refused.
    #[test]
    fn the_first_key_to_log_in_with_a_serial_keeps_it() {
        let (d, rule) = tables();
        let (s, uid) = book(&d);
        let p = d.path();
        let at = Place {
            ops: None,
            push: None,
            root: &Yes,
            tables: &p,
            state: &p,
            rule,
            serials: Serials {
                dir: &s,
                owner_uid: uid,
                bind_new: true,
            },
        };
        let a = cert("ez2s-0123456789abcdef-a", 1);
        let b = cert("ez2s-0123456789abcdef-b", 2);
        let mut lines: Vec<String> = Vec::new();
        let mut log = |l: &str| {
            lines.push(l.to_owned());
            true
        };
        let go = |c: Option<&Cert>, p: &dyn Pct, log: &mut dyn FnMut(&str) -> bool| {
            serve("acmetrade", "owner", Some("status"), c, at, p, log)
        };
        assert_eq!(go(Some(&a), &Fake, &mut log).1, 0, "reason: first_login");
        assert_eq!(go(Some(&a), &Fake, &mut log).1, 0, "reason: same_key_again");
        let r = (format!("{REFUSED}\n"), 2);
        assert_eq!(go(Some(&b), &NeverAsked, &mut log), r, "reason: second_key");
        assert_eq!(
            go(Some(&cert("ez2-k1", 1)), &NeverAsked, &mut log),
            r,
            "reason: no_serial_code"
        );
        assert_eq!(go(None, &NeverAsked, &mut log), r, "reason: no_certificate");
        let binds: Vec<&str> = lines
            .iter()
            .map(|l| l.split(' ').find(|f| f.starts_with("bind=")).unwrap_or("?"))
            .collect();
        assert_eq!(
            binds,
            [
                "bind=intent",
                "bind=new",
                "bind=same",
                "bind=other",
                "bind=none",
                "bind=none"
            ],
            "reason: bind_words"
        );
        assert_eq!(
            std::fs::read_to_string(s.join(CODE)).unwrap(),
            format!("{}\n", key(1))
        );
        let left: Vec<_> = std::fs::read_dir(&s)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(
            left,
            [std::ffi::OsString::from(CODE)],
            "reason: temporary_left"
        );
    }

    /// A book that cannot be trusted refuses: a folder others may enter, an empty or bad line, a
    /// link; an intent line that cannot be written ⇒ refused and nothing bound.
    #[test]
    fn a_serial_book_not_kept_safe_refuses() {
        let (d, _) = tables();
        let (s, uid) = book(&d);
        let b = Serials {
            dir: &s,
            owner_uid: uid,
            bind_new: true,
        };
        assert_eq!(b.look(CODE, &key(1)), Bound::Free);
        assert_eq!(
            b.look(CODE, "SHA256:short"),
            Bound::No,
            "reason: bad_key_fp"
        );
        std::fs::set_permissions(&s, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(b.look(CODE, &key(1)), Bound::No, "reason: open_folder");
        assert_eq!(b.bind(CODE, &key(1)), Bound::No, "reason: open_folder_bind");
        std::fs::set_permissions(&s, std::fs::Permissions::from_mode(0o700)).unwrap();
        std::fs::set_permissions(d.0.join("lib"), std::fs::Permissions::from_mode(0o711)).unwrap();
        assert_eq!(b.look(CODE, &key(1)), Bound::No, "reason: open_parent");
        std::fs::set_permissions(d.0.join("lib"), std::fs::Permissions::from_mode(0o700)).unwrap();
        let f = s.join(CODE);
        for (text, why) in [("", "empty"), ("SHA256:x\n", "bad_line"), ("junk", "junk")] {
            std::fs::write(&f, text).unwrap();
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)).unwrap();
            assert_eq!(b.look(CODE, &key(1)), Bound::No, "reason: {why}");
            assert_eq!(b.bind(CODE, &key(1)), Bound::No, "reason: {why}_bind");
        }
        std::fs::write(&f, format!("{}\n", key(1))).unwrap();
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            b.look(CODE, &key(1)),
            Bound::No,
            "reason: readable_by_others"
        );
        std::fs::remove_file(&f).unwrap();
        let elsewhere = d.0.join("elsewhere");
        std::fs::write(&elsewhere, format!("{}\n", key(1))).unwrap();
        std::fs::set_permissions(&elsewhere, std::fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &f).unwrap();
        assert_eq!(b.look(CODE, &key(1)), Bound::No, "reason: link");
        std::fs::remove_file(&f).unwrap();
        // the intent line comes first: not written ⇒ refused, not bound
        let (d2, rule) = tables();
        let p = d2.path();
        let at = Place {
            ops: None,
            push: None,
            root: &Yes,
            tables: &p,
            state: &p,
            rule,
            serials: b,
        };
        let mut broken = |_: &str| false;
        let c = cert("ez2s-0123456789abcdef-a", 1);
        assert_eq!(
            serve(
                "acmetrade",
                "owner",
                Some("status"),
                Some(&c),
                at,
                &NeverAsked,
                &mut broken
            ),
            (format!("{REFUSED}\n"), 2),
            "reason: bound_without_a_record"
        );
        assert_eq!(
            b.look(CODE, &key(1)),
            Bound::Free,
            "reason: bound_without_a_record"
        );
    }

    /// 90856 14:48: two keys logging in first at once ⇒ exactly one is bound (20 rounds × 8 keys).
    #[test]
    fn keys_racing_for_one_serial_bind_exactly_one() {
        let (d, _) = tables();
        let (s, uid) = book(&d);
        let b = Serials {
            dir: &s,
            owner_uid: uid,
            bind_new: true,
        };
        for round in 0..20u8 {
            let code = format!("{round:016x}");
            let won: usize = std::thread::scope(|t| {
                let hs: Vec<_> = (0..8u8)
                    .map(|k| {
                        let code = &code;
                        t.spawn(move || b.bind(code, &key(k)) == Bound::Same)
                    })
                    .collect();
                hs.into_iter().map(|h| usize::from(h.join().unwrap())).sum()
            });
            assert_eq!(won, 1, "reason: race_round_{round}");
        }
        let names: Vec<String> = std::fs::read_dir(&s)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert!(
            names.iter().all(|n| !n.starts_with(".tmp")),
            "reason: temporary_left"
        );
    }

    /// 3e53b 12-02 L2: the installed gate's book binds no first login, in the book the
    /// signed sheets write to (the entry takes it from Serials::live).
    #[test]
    fn the_installed_gate_binds_no_first_login() {
        let live = Serials::live(0);
        assert!(!live.bind_new, "reason: live_bind_new_off");
        assert_eq!(
            live.dir,
            Path::new("/var/lib/ez2-host-gate/serials"),
            "reason: live_book_place"
        );
    }

    /// f163c 12-02 L3: the installed entry takes its book from Serials::live and sets no
    /// bind_new of its own (a literal written back in ez2gate.rs would pass the test above).
    #[test]
    fn the_installed_entry_takes_the_live_book() {
        let entry = include_str!("ez2gate.rs");
        assert_eq!(
            entry.matches("serials: gate::Serials::live(me),").count(),
            1,
            "reason: entry_uses_live"
        );
        assert!(
            !entry.contains("bind_new"),
            "reason: entry_sets_no_bind_new"
        );
    }

    /// f163c 12-02 L1: two binds in one process on the same clock reading get two names.
    #[test]
    fn two_binds_on_one_clock_reading_get_two_temporary_names() {
        assert_ne!(tmp_name(7), tmp_name(7), "reason: tmp_names_differ");
    }

    /// c2f0b 12-02 (keys_racing red, race_round_11): a temporary name already taken (another
    /// bind's, same process) is neither used nor removed, and nothing is bound by it.
    #[test]
    fn a_temporary_name_already_taken_is_not_used_or_removed() {
        use std::os::unix::fs::OpenOptionsExt;
        let (d, _) = tables();
        let (s, uid) = book(&d);
        let b = Serials {
            dir: &s,
            owner_uid: uid,
            bind_new: true,
        };
        let theirs = s.join(".tmp-same");
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&theirs)
            .unwrap();
        std::fs::write(&theirs, format!("{}\n", key(9))).unwrap();
        let got = b.bind_at("00000000000000aa", &key(1), ".tmp-same", &|| {});
        assert_eq!(got, Bound::No, "reason: taken_name_refused");
        assert_eq!(
            std::fs::read_to_string(&theirs).ok(),
            Some(format!("{}\n", key(9))),
            "reason: taken_name_kept"
        );
        assert_eq!(
            b.look("00000000000000aa", &key(1)),
            Bound::Free,
            "reason: taken_name_binds_nothing"
        );
    }

    /// c2f0b 12-02: the temporary file swapped for another key's between the write and the
    /// link (what a shared name lets happen) ⇒ the caller is not let in on the other key's line.
    #[test]
    fn a_temporary_file_swapped_before_the_link_does_not_let_the_caller_in() {
        use std::os::unix::fs::OpenOptionsExt;
        let (d, _) = tables();
        let (s, uid) = book(&d);
        let b = Serials {
            dir: &s,
            owner_uid: uid,
            bind_new: true,
        };
        let tmp = s.join(".tmp-swap");
        let swap = || {
            std::fs::remove_file(&tmp).unwrap();
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&tmp)
                .unwrap();
            std::io::Write::write_all(&mut f, format!("{}\n", key(9)).as_bytes()).unwrap();
        };
        let got = b.bind_at("00000000000000bb", &key(1), ".tmp-swap", &swap);
        assert_eq!(got, Bound::No, "reason: swapped_not_let_in");
        assert_eq!(
            b.look("00000000000000bb", &key(1)),
            Bound::No,
            "reason: swapped_not_bound_to_caller"
        );
        assert_eq!(
            b.look("00000000000000bb", &key(9)),
            Bound::Same,
            "reason: swapped_line_is_the_other_key"
        );
    }

    /// M1 / N7: every run, a refusal too, writes its line first; closed words, codes and
    /// fingerprints only (no client text, no vmid); a line that cannot be written ⇒ only the refusal.
    #[test]
    fn every_run_writes_one_audit_line_before_it_answers() {
        let (d, rule) = tables();
        let (s, uid) = book(&d);
        let p = d.path();
        let at = Place {
            ops: None,
            push: None,
            root: &Yes,
            tables: &p,
            state: &p,
            rule,
            serials: Serials {
                dir: &s,
                owner_uid: uid,
                bind_new: true,
            },
        };
        std::fs::write(s.join(CODE), format!("{}\n", key(1))).unwrap();
        std::fs::set_permissions(s.join(CODE), std::fs::Permissions::from_mode(0o600)).unwrap();
        let c = cert("ez2s-0123456789abcdef-a", 1);
        let mut lines: Vec<String> = Vec::new();
        let mut log = |l: &str| {
            lines.push(l.to_owned());
            true
        };
        let ok = serve(
            "acmetrade",
            "owner",
            Some("ct-status qrst6723"),
            Some(&c),
            at,
            &Fake,
            &mut log,
        );
        assert_eq!(ok, ("qrst6723 stopped\n".into(), 0));
        let no = serve(
            "acmetrade",
            "owner",
            Some("ct-status zzzz7777; id"),
            Some(&c),
            at,
            &NeverAsked,
            &mut log,
        );
        assert_eq!(no.1, 2);
        let _ = serve(
            "acmetrade",
            "root",
            Some("status"),
            None,
            at,
            &NeverAsked,
            &mut log,
        );
        let (k, ca) = (key(1), key(200));
        assert_eq!(
            lines,
            [
                format!("customer=acmetrade role=owner key_id=ez2s-0123456789abcdef-a serial=7 ca={ca} key={k} bind=same action=ct-status ct=qrst6723 cmd_len=18 rc=0"),
                format!("customer=acmetrade role=owner key_id=ez2s-0123456789abcdef-a serial=7 ca={ca} key={k} bind=same action=refused ct=- cmd_len=22 rc=2"),
                "customer=acmetrade role=- key_id=- serial=- ca=- key=- bind=none action=refused ct=- cmd_len=6 rc=2".to_owned(),
            ],
            "reason: audit_lines"
        );
        assert!(!lines
            .iter()
            .any(|l| l.contains("zzzz7777") || l.contains("137")));
        let mut broken = |_: &str| false;
        assert_eq!(
            serve(
                "acmetrade",
                "owner",
                Some("status"),
                Some(&c),
                at,
                &Fake,
                &mut broken
            ),
            (format!("{REFUSED}\n"), 2),
            "reason: answered_without_a_record"
        );
    }

    /// 3e53b 主機套用單審稿: on the host only a code the signed sheet bound lets
    /// anyone in (a first login binds nothing), and no certificate longer than a year + 5 minutes.
    #[test]
    fn only_a_code_the_sheet_bound_lets_anyone_in() {
        let (d, rule) = tables();
        let (s, uid) = book(&d);
        let p = d.path();
        let at = Place {
            ops: None,
            push: None,
            root: &Yes,
            tables: &p,
            state: &p,
            rule,
            serials: Serials {
                dir: &s,
                owner_uid: uid,
                bind_new: false,
            },
        };
        std::fs::write(s.join(CODE), format!("{}\n", key(1))).unwrap();
        std::fs::set_permissions(s.join(CODE), std::fs::Permissions::from_mode(0o600)).unwrap();
        let mut lines: Vec<String> = Vec::new();
        let mut log = |l: &str| {
            lines.push(l.to_owned());
            true
        };
        let go = |c: &Cert, p: &dyn Pct, log: &mut dyn FnMut(&str) -> bool| {
            serve("acmetrade", "owner", Some("status"), Some(c), at, p, log)
        };
        let r = (format!("{REFUSED}\n"), 2);
        let a = cert("ez2s-0123456789abcdef-a", 1);
        assert_eq!(go(&a, &Fake, &mut log).1, 0, "reason: bound_by_the_sheet");
        let other_key = cert("ez2s-0123456789abcdef-b", 2);
        assert_eq!(
            go(&other_key, &NeverAsked, &mut log),
            r,
            "reason: other_key"
        );
        let unknown = cert("ez2s-fedcba9876543210-a", 1);
        assert_eq!(
            go(&unknown, &NeverAsked, &mut log),
            r,
            "reason: serial_unknown"
        );
        assert!(
            !s.join("fedcba9876543210").exists(),
            "reason: first_login_bound"
        );
        let long = Cert {
            valid_before: a.valid_after + MAX_LIFE + 1,
            ..a.clone()
        };
        assert_eq!(go(&long, &NeverAsked, &mut log), r, "reason: life_too_long");
        let edge = Cert {
            valid_before: a.valid_after + MAX_LIFE,
            ..a.clone()
        };
        assert_eq!(
            go(&edge, &Fake, &mut log).1,
            0,
            "reason: seven_days_and_five_minutes"
        );
        let binds: Vec<&str> = lines
            .iter()
            .map(|l| l.split(' ').find(|f| f.starts_with("bind=")).unwrap_or("?"))
            .collect();
        assert_eq!(
            binds,
            [
                "bind=same",
                "bind=other",
                "bind=serial_unknown",
                "bind=life_too_long",
                "bind=same"
            ],
            "reason: bind_words"
        );
    }
}
