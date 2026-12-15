//! One `SendEmail` call of Amazon SES v2, made by curl: its settings (the key too) go in on stdin, so
//! neither the key nor an address is ever a program argument. What came back is judged by the error's
//! NAME: a suspended account, a paused one and a refused text are all status 400.
use serde_json::{json, Value};

pub const CURL: &str = "/usr/bin/curl";
/// `-q` first: no settings file of the account is read
pub const ARGS: [&str; 3] = ["-q", "-K", "-"];

pub struct Key {
    id: String,
    secret: String,
}

impl Key {
    /// two lines: the key's id, its secret
    pub fn read(s: &str) -> Option<Key> {
        let mut l = s.lines();
        let (id, secret) = (l.next()?, l.next()?);
        let ok = l.next().is_none()
            && (16..=128).contains(&id.len())
            && id
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            && secret.len() == 40
            && secret
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'/' || b == b'+');
        ok.then(|| Key {
            id: id.into(),
            secret: secret.into(),
        })
    }
}

pub fn region_ok(s: &str) -> bool {
    (5..=25).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Narrower than the mail rules on purpose: one plain address, no name, nothing quoted.
pub fn address_ok(s: &str) -> bool {
    let Some((a, d)) = s.split_once('@') else {
        return false;
    };
    (1..=64).contains(&a.len())
        && a.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'%' | b'+' | b'-'))
        && !a.starts_with('.')
        && !a.ends_with('.')
        && !a.contains("..")
        && crate::notice::domain_ok(&d.to_ascii_lowercase())
}

/// A value inside double quotes in curl's settings.
fn quoted(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 16);
    for c in s.chars() {
        match c {
            '\\' => o.push_str("\\\\"),
            '"' => o.push_str("\\\""),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c => o.push(c),
        }
    }
    o
}

pub fn settings(
    region: &str,
    key: &Key,
    from: &str,
    to: &str,
    subject: &str,
    text: &str,
) -> String {
    let body = json!({
        "FromEmailAddress": from,
        "Destination": {"ToAddresses": [to]},
        "Content": {"Simple": {
            "Subject": {"Data": subject, "Charset": "UTF-8"},
            "Body": {"Text": {"Data": text, "Charset": "UTF-8"}},
        }},
    })
    .to_string();
    let lines = [
        (
            "url",
            format!("https://email.{region}.amazonaws.com/v2/email/outbound-emails"),
        ),
        ("request", "POST".into()),
        ("proto", "=https".into()),
        ("noproxy", "*".into()),
        ("max-time", "20".into()),
        ("max-filesize", "65536".into()),
        ("aws-sigv4", format!("aws:amz:{region}:ses")),
        ("user", format!("{}:{}", key.id, key.secret)),
        ("header", "Content-Type: application/json".into()),
        ("data-raw", body),
        (
            "write-out",
            "\n%{http_code} %header{x-amzn-errortype}".into(),
        ),
    ];
    let mut o = String::from("silent\n");
    for (k, v) in lines {
        o.push_str(&format!("{k} = \"{}\"\n", quoted(&v)));
    }
    o
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// SES took it; its message id
    Sent(String),
    /// passes by itself
    Retry(String),
    /// a person has to look. `all` = it would be the same for every other mail
    Hold { why: String, all: bool },
}

fn hold(why: &str, all: bool) -> Answer {
    Answer::Hold {
        why: why.into(),
        all,
    }
}

/// `rc` is curl's exit code, `out` what it printed.
pub fn judge(rc: Option<i32>, out: &[u8]) -> Answer {
    match rc {
        Some(0) => {}
        // the certificate, or the list of who may sign one
        Some(60 | 77 | 83 | 90 | 91) => return hold("certificate", true),
        // settings curl does not take, no curl, a protocol it was told not to use
        Some(1 | 2 | 3 | 4 | 26 | 43 | 126 | 127) => return hold("curl-settings", true),
        Some(n) => return Answer::Retry(format!("curl-{n}")),
        None => return Answer::Retry("curl-killed".into()),
    }
    let out = String::from_utf8_lossy(out);
    let Some((body, last)) = out.rsplit_once('\n') else {
        return hold("answer-not-read", false);
    };
    let (status, name) = last.split_once(' ').unwrap_or((last, ""));
    let name = name.split(':').next().unwrap_or("").trim();
    if status == "200" {
        let id = serde_json::from_str::<Value>(body)
            .ok()
            .and_then(|v| v.get("MessageId")?.as_str().map(String::from));
        return match id {
            Some(i)
                if (1..=100).contains(&i.len())
                    && i.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') =>
            {
                Answer::Sent(i)
            }
            _ => hold("no-message-id", false),
        };
    }
    match name {
        "TooManyRequestsException" => Answer::Retry("too-many".into()),
        "AccountSuspendedException" => hold("account-suspended", true),
        "SendingPausedException" => hold("sending-paused", true),
        "MailFromDomainNotVerifiedException" => hold("from-not-verified", true),
        "LimitExceededException" => hold("limit-exceeded", true),
        "MessageRejected" => hold("message-rejected", false),
        "BadRequestException" => hold("bad-request", false),
        _ if status == "429" => Answer::Retry("too-many".into()),
        _ if status.len() == 3 && status.starts_with('5') => {
            Answer::Retry(format!("status-{status}"))
        }
        _ if status == "403" => hold("refused-403", true),
        _ => hold("error-not-known", false),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn key() -> Key {
        Key::read(&format!("AKIATESTTESTTEST0000\n{}\n", "s".repeat(40))).unwrap()
    }

    #[test]
    fn the_settings_hold_one_line_each_whatever_the_text() {
        let s = settings(
            "eu-central-1",
            &key(),
            "no-reply@example.com",
            "o@example.com",
            "S",
            "a\nurl = \"https://x.invalid\"\n\\",
        );
        assert_eq!(s.lines().count(), 12, "{s}");
        assert_eq!(s.lines().filter(|l| l.starts_with("url")).count(), 1);
        assert!(s.contains(
            "url = \"https://email.eu-central-1.amazonaws.com/v2/email/outbound-emails\""
        ));
    }

    #[test]
    fn the_key_is_two_plain_lines() {
        let s = "s".repeat(40);
        for bad in [
            "".into(),
            "AKIATESTTESTTEST0000".into(),
            format!("AKIATESTTESTTEST0000\n{s}\nx"),
            format!("akiatesttesttest0000\n{s}"),
            format!("AKIATESTTESTTEST0000\n{s}\""),
            format!("AKIATESTTESTTEST0000 \n{s}"),
        ] {
            assert!(Key::read(&bad).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn addresses() {
        for ok in ["a@example.com", "a.b+c@mail.example.com", "A_b@Example.com"] {
            assert!(address_ok(ok), "{ok}");
        }
        for bad in [
            "",
            "a",
            "@example.com",
            "a@",
            "a@b",
            "a b@example.com",
            "a@example.com,b@example.com",
            "x <a@example.com>",
            "a@@example.com",
            "a@example.com\n",
            "\"a\"@example.com",
            ".a@example.com",
            "a..b@example.com",
        ] {
            assert!(!address_ok(bad), "{bad:?}");
        }
    }

    fn j(rc: i32, out: &str) -> Answer {
        judge(Some(rc), out.as_bytes())
    }

    #[test]
    fn sent_only_with_a_message_id() {
        assert_eq!(
            j(0, "{\"MessageId\":\"0100-ab\"}\n200 "),
            Answer::Sent("0100-ab".into())
        );
        for out in [
            "{}\n200 ",
            "\n200 ",
            "{\"MessageId\":\"\"}\n200 ",
            "{\"MessageId\":\"a\\nb\"}\n200 ",
            "{\"MessageId\":7}\n200 ",
        ] {
            assert_eq!(j(0, out), hold("no-message-id", false), "{out:?}");
        }
    }

    #[test]
    fn the_name_counts_not_the_status() {
        assert_eq!(
            j(0, "{}\n400 AccountSuspendedException"),
            hold("account-suspended", true)
        );
        assert_eq!(
            j(
                0,
                "{}\n400 SendingPausedException:http://internal.amazon.com/x"
            ),
            hold("sending-paused", true)
        );
        assert_eq!(
            j(0, "{}\n400 MessageRejected"),
            hold("message-rejected", false)
        );
        assert_eq!(
            j(0, "{}\n400 TooManyRequestsException"),
            Answer::Retry("too-many".into())
        );
        assert_eq!(j(0, "{}\n400 SomethingNew"), hold("error-not-known", false));
        assert_eq!(j(0, "{}\n302 "), hold("error-not-known", false));
        assert_eq!(
            j(0, "{}\n403 SignatureDoesNotMatch"),
            hold("refused-403", true)
        );
        assert_eq!(j(0, "{}\n429 "), Answer::Retry("too-many".into()));
        assert_eq!(j(0, "oops\n503 "), Answer::Retry("status-503".into()));
    }

    #[test]
    fn curl_itself() {
        assert_eq!(j(28, ""), Answer::Retry("curl-28".into()));
        assert_eq!(j(60, ""), hold("certificate", true));
        assert_eq!(j(2, ""), hold("curl-settings", true));
        assert_eq!(judge(None, b""), Answer::Retry("curl-killed".into()));
        assert_eq!(j(0, ""), hold("answer-not-read", false));
    }
}
