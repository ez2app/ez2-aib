//! One file of the ready folder: one operation, 1 to 5 items. Anything not known is refused whole.
use serde::Deserialize;

pub const MAX_BYTES: u64 = 16 * 1024;
pub const MAX_ITEMS: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Event {
    SshKeyAdd,
    SshKeyExtend,
    SshKeyRemove,
    LoginLinkFirst,
    SshUserAdd,
    SshUserExtend,
    SshUserStop,
    SshUserVouch,
    SshUserPause,
    SshUserResume,
    ComputerStop,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub event: Event,
    /// the site's first domain; every event but `computer-stop`
    pub domain: Option<String>,
    /// the SSH user; the `ssh-user-*` events. `-` = not known
    pub name: Option<String>,
    /// the last 8 characters of the key's fingerprint; the `ssh-*` events
    pub key8: Option<String>,
    /// UTC, to the minute; add and extend
    pub until: Option<String>,
    /// the last 4 characters of the stopped computer's code; `computer-stop`
    pub stopped: Option<String>,
    /// how many SSH users that computer vouched for and are now held; `computer-stop`
    pub held: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notice {
    pub v: u8,
    pub op: String,
    pub tenant: String,
    /// UTC, to the minute
    pub at: String,
    /// the owner who signed. `-` = not known
    pub by: String,
    /// the last 4 characters of the code of the computer it was signed on
    pub computer: String,
    pub items: Vec<Item>,
}

fn all(s: &str, min: usize, max: usize, ok: impl Fn(u8) -> bool) -> bool {
    (min..=max).contains(&s.len()) && s.bytes().all(ok)
}

/// The operation code is also the file name: `20261210T060000Z-0a1b2c3d`, exactly that shape.
pub fn op_ok(s: &str) -> bool {
    s.len() == 25
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 => b == b'T',
            15 => b == b'Z',
            16 => b == b'-',
            0..=14 => b.is_ascii_digit(),
            _ => matches!(b, b'0'..=b'9' | b'a'..=b'f'),
        })
}

pub fn tenant_ok(s: &str) -> bool {
    all(s, 1, 32, |b| {
        b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'
    }) && !s.starts_with('-')
}

pub fn domain_ok(s: &str) -> bool {
    s.len() <= 253
        && s.contains('.')
        && s.split('.').all(|l| {
            all(l, 1, 63, |b| {
                b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'
            }) && !l.starts_with('-')
                && !l.ends_with('-')
        })
}

/// The name rule of the signed operations (section 12.4), or `-`.
pub fn name_ok(s: &str, max: usize) -> bool {
    let word = |c: char| {
        c.is_ascii_alphanumeric()
            || (matches!(c, '\u{00C0}'..='\u{017F}') && c != '\u{00D7}' && c != '\u{00F7}')
            || matches!(c, '\u{3400}'..='\u{4DBF}' | '\u{4E00}'..='\u{9FFF}')
            || matches!(c, '\u{3041}'..='\u{3096}' | '\u{309D}'..='\u{309E}')
            || matches!(c, '\u{30A1}'..='\u{30FA}' | '\u{30FC}'..='\u{30FE}')
            || matches!(c, '\u{AC00}'..='\u{D7A3}')
    };
    if s == "-" {
        return true;
    }
    (1..=max).contains(&s.chars().count())
        && s.chars()
            .all(|c| word(c) || matches!(c, ' ' | '-' | '.' | '_'))
        && s.chars().any(word)
        && !s.starts_with(' ')
        && !s.ends_with(' ')
        && !s.contains("  ")
}

fn key8_ok(s: &str) -> bool {
    all(s, 8, 8, |b| {
        b.is_ascii_alphanumeric() || b == b'+' || b == b'/'
    })
}

fn last4_ok(s: &str) -> bool {
    all(s, 4, 4, |b| b.is_ascii_alphanumeric())
}

/// `2026-12-10T09:05Z` as minutes since 1970, or None.
pub fn minutes(s: &str) -> Option<i64> {
    let b = s.as_bytes();
    if b.len() != 17
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b'Z'
    {
        return None;
    }
    let n = |r: std::ops::Range<usize>| -> Option<i64> {
        let p = s.get(r)?;
        if p.bytes().all(|c| c.is_ascii_digit()) {
            p.parse().ok()
        } else {
            None
        }
    };
    let (y, m, d, hh, mm) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?);
    if !(2020..=2100).contains(&y) || !(1..=12).contains(&m) || d < 1 || hh > 23 || mm > 59 {
        return None;
    }
    let days = days_from_civil(y, m, d);
    // a day the month does not have comes back as another date
    if civil_from_days(days) != (y, m, d) {
        return None;
    }
    Some(days * 1440 + hh * 60 + mm)
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        yoe + era * 400 + i64::from(m <= 2),
        m,
        doy - (153 * mp + 2) / 5 + 1,
    )
}

/// The same moment as people in Taiwan read it.
pub fn taiwan(minutes: i64) -> String {
    let t = minutes + 480;
    let (y, m, d) = civil_from_days(t.div_euclid(1440));
    let r = t.rem_euclid(1440);
    format!("{y:04}-{m:02}-{d:02} {:02}:{:02}", r / 60, r % 60)
}

impl Item {
    /// Exactly the fields its event has, each by its rule.
    fn ok(&self) -> bool {
        use Event::*;
        let user = matches!(
            self.event,
            SshUserAdd | SshUserExtend | SshUserStop | SshUserVouch | SshUserPause | SshUserResume
        );
        let key = user || matches!(self.event, SshKeyAdd | SshKeyExtend | SshKeyRemove);
        let until = matches!(
            self.event,
            SshKeyAdd | SshKeyExtend | SshUserAdd | SshUserExtend
        );
        let stop = self.event == ComputerStop;
        let has = |v: &Option<String>, want: bool, ok: &dyn Fn(&str) -> bool| match v {
            Some(s) => want && ok(s),
            None => !want,
        };
        has(&self.domain, !stop, &domain_ok)
            && has(&self.name, user, &|s| name_ok(s, 24))
            && has(&self.key8, key, &key8_ok)
            && has(&self.until, until, &|s| minutes(s).is_some())
            && has(&self.stopped, stop, &last4_ok)
            && self.held.is_some() == stop
    }
}

impl Notice {
    /// `op` is the file's name without `.json`. The error is the word the alert shows.
    pub fn read(bytes: &[u8], op: &str) -> Result<Notice, &'static str> {
        let n: Notice = serde_json::from_slice(bytes).map_err(|_| "notice-not-read")?;
        let ok = n.v == 1
            && op_ok(&n.op)
            && n.op == op
            && tenant_ok(&n.tenant)
            && minutes(&n.at).is_some()
            && name_ok(&n.by, 40)
            && last4_ok(&n.computer)
            && (1..=MAX_ITEMS).contains(&n.items.len())
            && n.items.iter().all(Item::ok);
        if ok {
            Ok(n)
        } else {
            Err("notice-field")
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::{json, Value};

    pub(crate) fn add(op: &str) -> Value {
        json!({"v": 1, "op": op, "tenant": "c0testtest000", "at": "2026-12-10T09:05Z", "by": "測試 owner",
            "computer": "a1b2", "items": [{"event": "ssh-user-add", "domain": "shop.example.com", "name": "花店小林",
            "key8": "Ab+/1234", "until": "2027-03-01T00:00Z"}]})
    }

    fn read(v: &Value) -> Result<Notice, &'static str> {
        Notice::read(v.to_string().as_bytes(), "20261210T060000Z-00000001")
    }

    #[test]
    fn a_whole_notice_is_read() {
        assert!(read(&add("20261210T060000Z-00000001")).is_ok());
        assert_eq!(
            read(&add("20261210T060000Z-00000002")),
            Err("notice-field"),
            "the name of the file is another operation"
        );
    }

    #[test]
    fn a_mail_address_or_any_other_field_is_refused() {
        for at in ["to", "email", "subject"] {
            let mut v = add("20261210T060000Z-00000001");
            v[at] = json!("x@example.com");
            assert_eq!(read(&v), Err("notice-not-read"), "{at}");
            let mut v = add("20261210T060000Z-00000001");
            v["items"][0][at] = json!("x@example.com");
            assert_eq!(read(&v), Err("notice-not-read"), "item {at}");
        }
    }

    #[test]
    fn control_characters_and_odd_letters_are_refused() {
        for bad in [
            "a\nb",
            "a\rb",
            "a\u{202E}b",
            "a\u{200B}b",
            "a@b",
            "a<b",
            " a",
            "a ",
            "a  b",
            "",
            "...",
            "ａ",
        ] {
            let mut v = add("20261210T060000Z-00000001");
            v["items"][0]["name"] = json!(bad);
            assert_eq!(read(&v), Err("notice-field"), "name {bad:?}");
            let mut v = add("20261210T060000Z-00000001");
            v["by"] = json!(bad);
            assert_eq!(read(&v), Err("notice-field"), "by {bad:?}");
        }
        for bad in [
            "shop.example.com\nx",
            "Shop.example.com",
            "shop",
            "a..b",
            "-a.b",
            "a.b/",
        ] {
            let mut v = add("20261210T060000Z-00000001");
            v["items"][0]["domain"] = json!(bad);
            assert_eq!(read(&v), Err("notice-field"), "domain {bad:?}");
        }
    }

    #[test]
    fn an_unknown_event_refuses_the_whole_file() {
        let mut v = add("20261210T060000Z-00000001");
        let mut two = v["items"][0].clone();
        two["event"] = json!("ssh-user-rename");
        v["items"].as_array_mut().unwrap().push(two);
        assert_eq!(read(&v), Err("notice-not-read"));
    }

    #[test]
    fn one_to_five_items() {
        let mut v = add("20261210T060000Z-00000001");
        let one = v["items"][0].clone();
        v["items"] = json!(vec![one.clone(); 5]);
        assert!(read(&v).is_ok());
        v["items"] = json!(vec![one; 6]);
        assert_eq!(read(&v), Err("notice-field"));
        v["items"] = json!([]);
        assert_eq!(read(&v), Err("notice-field"));
    }

    #[test]
    fn an_event_has_its_own_fields_and_no_others() {
        let mut v = add("20261210T060000Z-00000001");
        v["items"][0].as_object_mut().unwrap().remove("until");
        assert_eq!(read(&v), Err("notice-field"), "an add without its end");
        let mut v = add("20261210T060000Z-00000001");
        v["items"][0]["event"] = json!("ssh-user-stop");
        assert_eq!(read(&v), Err("notice-field"), "a stop with an end");
        let mut v = add("20261210T060000Z-00000001");
        v["items"] = json!([{"event": "computer-stop", "stopped": "c3d4", "held": 7}]);
        assert!(read(&v).is_ok());
        v["items"] = json!([{"event": "login-link-first", "domain": "shop.example.com"}]);
        assert!(read(&v).is_ok());
    }

    #[test]
    fn the_operation_code_has_one_shape() {
        assert!(op_ok("20261210T060000Z-0a1b2c3d"));
        for bad in [
            "20261210t060000z-0a1b2c3d",
            "20261210T060000Z-0A1B2C3D",
            "20261210T060000Z-0a1b2c3",
            "20261210T060000Z-0a1b2c3d0",
            "20261210T060000Z/0a1b2c3d",
            "../61210T060000Z-0a1b2c3d",
            "",
        ] {
            assert!(!op_ok(bad), "{bad}");
        }
    }

    #[test]
    fn times() {
        assert_eq!(minutes("1970-01-01T00:00Z"), None, "before 2020");
        assert_eq!(minutes("2026-12-10T09:05Z"), Some(29_948_225));
        assert_eq!(taiwan(29_948_225), "2026-12-10 17:05");
        assert_eq!(
            taiwan(minutes("2026-12-31T16:00Z").unwrap()),
            "2027-01-01 00:00"
        );
        assert!(minutes("2028-02-29T00:00Z").is_some());
        for bad in [
            "2027-02-29T00:00Z",
            "2026-13-01T00:00Z",
            "2026-12-10T24:00Z",
            "2026-12-10 09:05Z",
            "2026-12-10T09:05:00Z",
            "2026-12-+1T09:05Z",
        ] {
            assert_eq!(minutes(bad), None, "{bad}");
        }
    }
}
