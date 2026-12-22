//! Whether a key may be used without asking: the provider itself must hold it to no more than the
//! cap it has here (OpenRouter's `GET /key`), so that a wrong count here still stops there.
//!
//! What is missing, or is not what it should be, is a no.

use super::money::micro_of;
use serde_json::Value;

/// Why a key is used only for what the person sends themself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotAuto {
    /// It can change other keys: it is not kept at all.
    Management,
    /// The provider has no limit on it.
    NoLimit,
    /// The provider's limit is above the cap here.
    LimitHigh,
    /// The limit starts again more often than once a month.
    LimitPeriod,
    /// It is used at other companies outside of its limit.
    ByokOutside,
    /// What is left there is not enough.
    LimitReached,
    Unread,
}

impl NotAuto {
    pub fn code(self) -> &'static str {
        match self {
            NotAuto::Management => "management_key",
            NotAuto::NoLimit => "provider_no_limit",
            NotAuto::LimitHigh => "provider_limit_high",
            NotAuto::LimitPeriod => "provider_limit_period",
            NotAuto::ByokOutside => "byok_outside",
            NotAuto::LimitReached => "provider_limit_reached",
            NotAuto::Unread => "provider_unread",
        }
    }
}

/// `answer`: the whole of what `GET /key` said. `cap`: the key's own here. `need`: what is about
/// to be held.
pub fn auto(answer: &Value, cap: u64, need: u64) -> Result<(), NotAuto> {
    let d = answer.get("data").ok_or(NotAuto::Unread)?;
    let get = |k: &str| d.get(k).ok_or(NotAuto::Unread);
    let money = |v: &Value| match v {
        Value::Number(n) => micro_of(&n.to_string()).ok_or(NotAuto::Unread),
        _ => Err(NotAuto::Unread),
    };
    match get("is_management_key")?.as_bool() {
        Some(false) => {}
        Some(true) => return Err(NotAuto::Management),
        None => return Err(NotAuto::Unread),
    }
    let limit = match get("limit")? {
        Value::Null => return Err(NotAuto::NoLimit),
        v => money(v)?,
    };
    if limit > cap {
        return Err(NotAuto::LimitHigh);
    }
    match get("limit_reset")? {
        // none: once it is used up it stays so
        Value::Null => {}
        Value::String(s) if s == "monthly" => {}
        _ => return Err(NotAuto::LimitPeriod),
    }
    let inside = d.get("include_byok_in_limit").and_then(Value::as_bool) == Some(true);
    if !inside && money(get("byok_usage")?)? > 0 {
        return Err(NotAuto::ByokOutside);
    }
    let left = get("limit_remaining")?;
    if left.as_f64().is_some_and(|l| l <= 0.0) || money(left)? < need {
        return Err(NotAuto::LimitReached);
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // test code: a panic is the failure report
mod tests {
    use super::*;
    use serde_json::json;

    fn said(change: &Value) -> Value {
        let mut d = json!({"limit": 10, "limit_remaining": 8.5, "limit_reset": "monthly",
            "is_management_key": false, "include_byok_in_limit": false, "byok_usage": 0});
        for (k, v) in change.as_object().unwrap() {
            d[k] = v.clone();
        }
        json!({"data": d})
    }

    #[test]
    fn a_key_the_provider_holds_to_the_cap_is_used_by_itself() {
        for c in [
            json!({}),
            json!({"limit_reset": null}),
            json!({"limit": 0.5, "limit_remaining": 0.5}),
            json!({"byok_usage": 3, "include_byok_in_limit": true}),
        ] {
            assert_eq!(auto(&said(&c), 10_000_000, 246_816), Ok(()), "{c}");
        }
        assert_eq!(auto(&said(&json!({})), 10_000_000, 8_500_000), Ok(()));
    }

    #[test]
    fn a_key_the_provider_does_not_hold_is_not() {
        for (c, why) in [
            (json!({"is_management_key": true}), NotAuto::Management),
            (json!({"limit": null}), NotAuto::NoLimit),
            (json!({"limit": 10.000001}), NotAuto::LimitHigh),
            (json!({"limit_reset": "daily"}), NotAuto::LimitPeriod),
            (json!({"limit_reset": "weekly"}), NotAuto::LimitPeriod),
            (json!({"limit_reset": 1}), NotAuto::LimitPeriod),
            (json!({"byok_usage": 0.01}), NotAuto::ByokOutside),
            (json!({"limit_remaining": 0.2}), NotAuto::LimitReached),
            (json!({"limit_remaining": 0}), NotAuto::LimitReached),
            (json!({"limit_remaining": -1}), NotAuto::LimitReached),
            (json!({"limit": "10"}), NotAuto::Unread),
            (json!({"limit_remaining": null}), NotAuto::Unread),
            (json!({"is_management_key": null}), NotAuto::Unread),
        ] {
            assert_eq!(
                auto(&said(&c), 10_000_000, 246_816),
                Err(why),
                "reason: used_by_itself {c}"
            );
        }
        for k in [
            "is_management_key",
            "limit",
            "limit_reset",
            "byok_usage",
            "limit_remaining",
        ] {
            let mut a = said(&json!({}));
            a["data"].as_object_mut().unwrap().remove(k);
            assert_eq!(auto(&a, 10_000_000, 1), Err(NotAuto::Unread), "{k}");
        }
        assert_eq!(auto(&json!({}), 1, 1), Err(NotAuto::Unread));
    }
}
