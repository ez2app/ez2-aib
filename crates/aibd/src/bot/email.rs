//! The Email way of sending (shared bot core plan §9 預留, batch 9): for a bot that keeps its own
//! mailbox. Batch 9 builds only its setting, 「寄件信箱」 on the plugin page
//! ([`crate::plugin_settings`] field [`FIELD`]): the address aibd will send from. Andy creates
//! that mailbox himself; its account, password and server are never in code, a commit, a letter
//! or a log, and nothing here keeps or asks for them. Sending (which server, how it signs in) is
//! a later batch.

/// The shared setting that holds the sender address.
pub const FIELD: &str = "sender_mailbox";

/// An address's longest length, in bytes (RFC 5321's path limit).
pub const ADDR_MAX: usize = 254;

/// Whether `s` reads as one plain mail address: `local@domain`, ASCII, no spaces, no display
/// name, no second address, a domain with a dot and no empty label. Not a proof that it
/// receives mail; only that the page can save it and a later sender can use it as is.
pub fn addr_ok(s: &str) -> bool {
    if s.is_empty() || s.len() > ADDR_MAX || !s.is_ascii() {
        return false;
    }
    let Some((local, domain)) = s.split_once('@') else {
        return false;
    };
    let local_ok = !local.is_empty()
        && local.len() <= 64
        && !local.starts_with('.')
        && !local.ends_with('.')
        && !local.contains("..")
        && local
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-/=?^_`{|}~.".contains(&b));
    let labels: Vec<&str> = domain.split('.').collect();
    let domain_ok = labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        });
    local_ok && domain_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_address_is_taken() {
        for good in [
            "bot@example.com",
            "a.b+c@mail.example.org",
            "x_1@sub-1.example.net",
        ] {
            assert!(addr_ok(good), "{good}");
        }
    }

    #[test]
    fn anything_but_one_plain_address_is_refused() {
        for bad in [
            "",
            "bot",
            "bot@",
            "@example.com",
            "bot@example",
            "bot@@example.com",
            "bot@example..com",
            "bot@-example.com",
            ".bot@example.com",
            "b..ot@example.com",
            "bot @example.com",
            "Bot <bot@example.com>",
            "a@example.com,b@example.com",
            "bot@exämple.com",
            "bot@example.com\n",
        ] {
            assert!(!addr_ok(bad), "{bad:?}");
        }
        let long = format!("{}@example.com", "a".repeat(65));
        assert!(!addr_ok(&long));
        let longer = format!("a@{}.com", "b".repeat(ADDR_MAX));
        assert!(!addr_ok(&longer));
    }
}
