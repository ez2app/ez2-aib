//! 「長時間不限制」 (Andy 12-20, relayed: 「依照 aib 有一個原生的限制、然後他要開放一個長時間不
//! 限制的方法」): the bot on the other side (Muse first) is set to unlimited, and aib counts and
//! limits itself.
//!
//! - **Native cap:** a bot's letters an hour are the smaller of the capability table's value
//!   and the plugin page's setting ([`native_cap`]); the page can lower the table's ceiling,
//!   never raise it.
//! - **The switch:** one per bot on the plugin page, off by default, kept in the shared setting
//!   [`FIELD`] as a comma list of bot words. While it is on, that bot's letters ignore the
//!   per-hour cap ([`hourly_cap`] answers none) until the person turns it off; nothing turns it
//!   off on its own.
//! - **What stays on anyway:** the per-minute cap ([`super::limits`]), the same letter never
//!   going twice (each transport's key; [`super::local_folder::Ledger`] for Muse), the stuck
//!   reminder, and the loop guard ([`super::loop_guard`]), which pauses a seat whose bots answer
//!   each other with no person in between.

use serde_json::Value;

/// The shared setting: the bots whose switch is on, comma separated.
pub const FIELD: &str = "unlimited_bots";
/// Its longest value, in bytes.
pub const FIELD_MAX: usize = 128;

/// Whether `w` reads as a bot word (the capability table's `id` shape).
pub fn word_ok(w: &str) -> bool {
    !w.is_empty()
        && w.len() <= 32
        && w.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// The bots whose switch is on, from the shared settings' values: each word once, in order,
/// anything that is not a bot word dropped.
pub fn on_list(values: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in values[FIELD]
        .as_str()
        .unwrap_or("")
        .split(',')
        .map(str::trim)
    {
        if word_ok(w) && !out.iter().any(|o| o == w) {
            out.push(w.to_owned());
        }
    }
    out
}

/// Whether `bot`'s switch is on.
pub fn is_on(values: &Value, bot: &str) -> bool {
    on_list(values).iter().any(|w| w == bot)
}

/// The value [`FIELD`] takes after turning `bot`'s switch `on` or off (the page writes this).
pub fn with(values: &Value, bot: &str, on: bool) -> String {
    let mut l = on_list(values);
    l.retain(|w| w != bot);
    if on && word_ok(bot) {
        l.push(bot.to_owned());
    }
    l.join(",")
}

/// The native cap: the smaller of the table's ceiling and the page's setting, at least 1.
pub fn native_cap(table: i64, setting: i64) -> i64 {
    table.min(setting).max(1)
}

/// A bot's letters an hour: its native cap, or none while its switch is on.
pub fn hourly_cap(values: &Value, bot: &str, table: i64, setting: i64) -> Option<i64> {
    (!is_on(values, bot)).then(|| native_cap(table, setting))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_switch_is_off_until_a_bot_is_named() {
        assert!(!is_on(&json!({}), "musebot"));
        assert!(!is_on(&json!({"unlimited_bots": ""}), "musebot"));
        let v = json!({"unlimited_bots": "grokapi, musebot ,Bad Word,musebot"});
        assert_eq!(on_list(&v), ["grokapi", "musebot"]);
        assert!(is_on(&v, "musebot") && !is_on(&v, "claudebot"));
    }

    #[test]
    fn turning_it_on_and_off_keeps_the_others() {
        let v = json!({"unlimited_bots": "grokapi"});
        assert_eq!(with(&v, "musebot", true), "grokapi,musebot");
        assert_eq!(with(&v, "grokapi", false), "");
        assert_eq!(with(&v, "grokapi", true), "grokapi");
        assert_eq!(with(&v, "Not/A/Bot", true), "grokapi");
    }

    #[test]
    fn the_cap_is_the_smaller_one_and_goes_only_while_switched_on() {
        assert_eq!(native_cap(60, 30), 30);
        assert_eq!(
            native_cap(20, 30),
            20,
            "the page never raises the table's ceiling"
        );
        assert_eq!(native_cap(0, 0), 1);
        assert_eq!(hourly_cap(&json!({}), "musebot", 60, 30), Some(30));
        let on = json!({"unlimited_bots": "musebot"});
        assert_eq!(
            hourly_cap(&on, "musebot", 60, 30),
            None,
            "reason: switch_not_obeyed"
        );
        assert_eq!(hourly_cap(&on, "grokapi", 60, 30), Some(30));
    }
}
