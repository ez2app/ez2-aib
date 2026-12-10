//! The lines an owner signs about the people let in by ssh, and about another computer of the
//! customer (DESIGN-gate-signed-ops r7 §2, §12.3). Only the bytes: what is signed, and that each
//! value is one. Whether it agrees with the roster, the stopped list and the computer's file is
//! root's to look at. No I/O, and nothing here carries anything out.
//!
//! A name is stored and signed as unpadded base64url ([`name_signed`]), so no character of it can
//! be a line of its own.

use crate::site_operation_proof::{fingerprint_ok, until_secs, Access};
use aib_cloud::sshname;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;

/// The most people one signature vouches for again.
pub const VOUCH_MAX: usize = 5;

/// Signed in the place of an id or a name that is not known: only when stopping somebody the
/// roster does not (any longer) hold, who must be stopped all the same.
pub const UNKNOWN: &str = "-";

/// One person let into one site.
#[derive(Clone, Copy)]
pub struct Person<'a> {
    /// `u-` and 16 lower hex
    pub user: &'a str,
    /// as [`name_signed`] writes it
    pub name: &'a str,
    pub fingerprint: &'a str,
}

/// A person with their site, where one signature names several.
#[derive(Clone, Copy)]
pub struct Vouched<'a> {
    pub site: &'a str,
    pub domain: &'a str,
    pub person: Person<'a>,
}

/// Why a computer is stopped: no default, it says how much is cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Because {
    /// A new one took its place.
    Replaced,
    /// Lost, or nobody is sure.
    Lost,
}

impl Because {
    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "replaced" => Some(Because::Replaced),
            "lost" => Some(Because::Lost),
            _ => None,
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Because::Replaced => "replaced",
            Because::Lost => "lost",
        }
    }
}

/// Another computer of the customer, as the person tells it from the others.
#[derive(Clone, Copy)]
pub struct Computer<'a> {
    /// `c-` and 16 lower hex
    pub id: &'a str,
    /// whose it is
    pub member: &'a str,
    /// its end, `YYYY-MM-DDThh:mm:ssZ`
    pub end: &'a str,
}

/// `<head><16 lower hex>`.
fn id_ok(s: &str, head: &str) -> bool {
    s.strip_prefix(head)
        .is_some_and(|h| h.len() == 16 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
}

/// A name as it is stored and signed.
pub fn name_signed(name: &str) -> Option<String> {
    sshname::valid(name).then(|| URL_SAFE_NO_PAD.encode(name))
}

/// A signed name read back, for the window: the same rule again before it is shown.
pub fn name_of(signed: &str) -> Option<String> {
    let name = String::from_utf8(URL_SAFE_NO_PAD.decode(signed).ok()?).ok()?;
    sshname::valid(&name).then_some(name)
}

impl Person<'_> {
    fn lines(&self) -> Option<String> {
        let named = name_of(self.name).is_some();
        let ok = id_ok(self.user, "u-") && named && fingerprint_ok(self.fingerprint);
        ok.then(|| self.written())
    }

    fn written(&self) -> String {
        let (user, name, fp) = (self.user, self.name, self.fingerprint);
        format!("user {user}\nname {name}\nfingerprint {fp}\n")
    }

    /// The same person to be stopped: an id or a name that is not one is [`UNKNOWN`], so that
    /// neither keeps them in.
    pub fn to_stop(self) -> Self {
        Person {
            user: if id_ok(self.user, "u-") {
                self.user
            } else {
                UNKNOWN
            },
            name: if name_of(self.name).is_some() {
                self.name
            } else {
                UNKNOWN
            },
            ..self
        }
    }
}

/// `ssh-user-add` and `ssh-user-extend`: this person, with this key, until `until`.
pub fn until(of: &Access<'_>, who: &Person<'_>, until: &str) -> Option<String> {
    until_secs(until)?;
    Some(format!("{}{}until {until}\n", of.lines()?, who.lines()?))
}

/// `ssh-user-pause` and `ssh-user-resume`: exactly this person, until the other one is signed.
pub fn whom(of: &Access<'_>, who: &Person<'_>) -> Option<String> {
    Some(format!("{}{}", of.lines()?, who.lines()?))
}

/// `ssh-user-stop`: the fingerprint stops them; the rest as [`Person::to_stop`] leaves it.
pub fn stop(of: &Access<'_>, who: &Person<'_>) -> Option<String> {
    fingerprint_ok(who.fingerprint).then_some(())?;
    Some(format!("{}{}", of.lines()?, who.to_stop().written()))
}

/// `ssh-user-vouch`: one to [`VOUCH_MAX`] people, none twice; `member` signs.
pub fn vouch(member: &str, people: &[Vouched<'_>]) -> Option<String> {
    if !(1..=VOUCH_MAX).contains(&people.len()) {
        return None;
    }
    let mut out = format!("member {member}\ncount {}\n", people.len());
    for (i, p) in people.iter().enumerate() {
        let twice = people.iter().take(i).any(|o| {
            o.person.user == p.person.user || o.person.fingerprint == p.person.fingerprint
        });
        let at = Access {
            code: p.site,
            member,
            domain: p.domain,
        };
        // the same look at the site, the member and the domain as for one person
        at.lines()?;
        if twice {
            return None;
        }
        let (site, domain, who) = (p.site, p.domain, p.person.lines()?);
        out.push_str(&format!("site {site}\ndomain {domain}\n{who}"));
    }
    Some(out)
}

/// `computer-stop`: which one, whose, until when, and why.
pub fn computer_stop(member: &str, c: &Computer<'_>, because: Because) -> Option<String> {
    let end = aib_cloud::fresh::created_secs(c.end).map(aib_cloud::fresh::utc_stamp);
    let ok = aib_cloud::site::valid_code(member)
        && id_ok(c.id, "c-")
        && aib_cloud::site::valid_code(c.member)
        && end.as_deref() == Some(c.end);
    ok.then(|| {
        format!(
            "member {member}\ncomputer {}\ncomputer_member {}\ncomputer_end {}\nbecause {}\n",
            c.id,
            c.member,
            c.end,
            because.word()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FP: &str = "SHA256:98A4H59s1QVGhU0lnG8FVnTT/b9NllrOYpX4ba0Ku2U";
    const FP2: &str = "SHA256:WECvvv4ALyF6F4RrM4TKkHRP1Ys6v5VwUQ2qNm0msWY";
    const OF: Access<'static> = Access {
        code: "abcd2345",
        member: "m-01",
        domain: "shop.example.com",
    };
    const WHO: Person<'static> = Person {
        user: "u-00000000000000aa",
        name: "6Iqx5bqX5bCP5p6X",
        fingerprint: FP,
    };
    const UNTIL: &str = "2027-03-01T00:00:00Z";

    fn one(user: &'static str, fingerprint: &'static str) -> Vouched<'static> {
        Vouched {
            site: OF.code,
            domain: OF.domain,
            person: Person {
                user,
                fingerprint,
                ..WHO
            },
        }
    }

    #[test]
    fn the_lines_are_these_in_this_order() {
        let who = format!(
            "user {}\nname 6Iqx5bqX5bCP5p6X\nfingerprint {FP}\n",
            WHO.user
        );
        let head = "member m-01\ndomain shop.example.com\n";
        assert_eq!(
            until(&OF, &WHO, UNTIL),
            Some(format!("{head}{who}until {UNTIL}\n"))
        );
        assert_eq!(stop(&OF, &WHO), Some(format!("{head}{who}")));
        assert_eq!(whom(&OF, &WHO), Some(format!("{head}{who}")));
        assert_eq!(
            vouch("m-01", &[one(WHO.user, FP)]),
            Some(format!(
                "member m-01\ncount 1\nsite abcd2345\ndomain shop.example.com\n{who}"
            ))
        );
        assert_eq!(name_of(WHO.name).as_deref(), Some("花店小林"));
        assert_eq!(name_signed("花店小林").as_deref(), Some(WHO.name));
        assert_eq!(name_signed("a\nb"), None, "reason: name_looked_at");
        // "a\nb": never shown
        assert_eq!(name_of("YQpi"), None, "reason: name_looked_at_again");
    }

    /// Everything but stopping needs every value; one that is not one signs nothing.
    #[test]
    fn a_value_that_is_not_one_is_not_signed() {
        let bad = [
            Person {
                user: "m-01",
                ..WHO
            },
            Person { user: "-", ..WHO },
            Person {
                // "a\nb"
                name: "YQpi",
                ..WHO
            },
            Person { name: "", ..WHO },
            Person { name: "-", ..WHO },
            Person {
                name: "花店小林",
                ..WHO
            },
            Person {
                fingerprint: "SHA256:short",
                ..WHO
            },
        ];
        for (i, p) in bad.iter().enumerate() {
            assert_eq!(until(&OF, p, UNTIL), None, "reason: extend_{i}");
            assert_eq!(whom(&OF, p), None, "reason: whom_{i}");
            let v = Vouched {
                person: *p,
                ..one(WHO.user, FP)
            };
            assert_eq!(vouch("m-01", &[v]), None, "reason: vouch_{i}");
        }
        for until in [
            "",
            "2027-03-01",
            "2027-03-01T00:00:30Z",
            "2027-02-30T00:00:00Z",
        ] {
            assert_eq!(until(&OF, &WHO, until), None, "reason: until_{until}");
        }
        for of in [
            Access { code: "abcd", ..OF },
            Access {
                member: "M 1",
                ..OF
            },
            Access {
                domain: "shop",
                ..OF
            },
        ] {
            assert_eq!(until(&of, &WHO, UNTIL), None, "reason: site_of_extend");
            assert_eq!(stop(&of, &WHO), None, "reason: site_of_stop");
            assert_eq!(whom(&of, &WHO), None, "reason: site_of_whom");
        }
    }

    /// The roster put back without them: no id and no name is known, and they are stopped.
    #[test]
    fn somebody_not_known_can_be_stopped_by_the_key_alone() {
        let nobody = Person {
            user: "",
            name: "YQpi",
            fingerprint: FP,
        };
        assert_eq!(
            stop(&OF, &nobody),
            Some(format!(
                "member m-01\ndomain shop.example.com\nuser -\nname -\nfingerprint {FP}\n"
            ))
        );
        let no_key = Person {
            fingerprint: "",
            ..WHO
        };
        assert_eq!(stop(&OF, &no_key), None, "reason: the_key_is_needed");
    }

    #[test]
    fn one_to_five_people_and_none_twice() {
        const U: [&str; 6] = [
            "u-0000000000000001",
            "u-0000000000000002",
            "u-0000000000000003",
            "u-0000000000000004",
            "u-0000000000000005",
            "u-0000000000000006",
        ];
        let fps: Vec<String> = (0..6).map(|n| format!("SHA256:{n:043}")).collect();
        let all: Vec<Vouched<'_>> = U
            .iter()
            .zip(&fps)
            .map(|(user, fingerprint)| Vouched {
                person: Person {
                    user,
                    fingerprint,
                    ..WHO
                },
                ..one(WHO.user, FP)
            })
            .collect();
        assert_eq!(vouch("m-01", &[]), None, "reason: nobody");
        let five = vouch("m-01", &all[..5]).expect("five are taken");
        assert!(five.starts_with("member m-01\ncount 5\n"));
        assert_eq!(five.lines().count(), 2 + 5 * 5);
        assert_eq!(vouch("m-01", &all), None, "reason: six");
        assert_eq!(
            vouch("m-01", &[one(U[0], FP), one(U[0], FP2)]),
            None,
            "reason: same_user"
        );
        assert_eq!(
            vouch("m-01", &[one(U[0], FP), one(U[1], FP)]),
            None,
            "reason: same_key"
        );
    }

    #[test]
    fn a_computer_is_named_so_a_person_knows_it_and_the_reason_has_no_default() {
        let c = Computer {
            id: "c-00000000000000bb",
            member: "m-02",
            end: "2027-02-08T09:10:11Z",
        };
        assert_eq!(
            computer_stop("m-01", &c, Because::Lost),
            Some(format!(
                "member m-01\ncomputer {}\ncomputer_member m-02\ncomputer_end {}\nbecause lost\n",
                c.id, c.end
            ))
        );
        for bad in [
            Computer { id: "c-bb", ..c },
            Computer { member: "", ..c },
            Computer {
                end: "2027-02-08",
                ..c
            },
            Computer {
                end: "2027-02-30T00:00:00Z",
                ..c
            },
        ] {
            assert_eq!(computer_stop("m-01", &bad, Because::Replaced), None);
        }
        assert_eq!(Because::parse("lost"), Some(Because::Lost));
        assert_eq!(Because::parse("replaced"), Some(Because::Replaced));
        for w in ["", "Lost", "lost ", "other"] {
            assert_eq!(Because::parse(w), None, "reason: {w:?}");
        }
    }
}
