//! What a model costs, from OpenRouter's public list, and the most one message can.
//!
//! Prices are whole millionths of a millionth of a dollar for one token ([`Model::in_pico`]),
//! read from the list's own decimal text, never through a rounded number. A model whose price is
//! not wholly understood is left out: a fee that is not known here cannot be held for.

use serde_json::{json, Map, Value};

/// Held for each message beside its bytes (role words and separators), for the request, and for
/// what a company writes around the tools.
const PER_MESSAGE: u64 = 64;
const PER_REQUEST: u64 = 1_024;
const TOOLS: u64 = 2_048;

/// One model that may be picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    pub id: String,
    pub name: String,
    /// The dearest a token in, or out, can be.
    pub in_pico: u64,
    pub out_pico: u64,
    /// The fee of one request, and of a web search, which some do for each one unasked.
    pub request_pico: u64,
    pub search_pico: u64,
    pub context: Option<u64>,
    /// It can ask for tools.
    pub tools: bool,
}

/// Fees for a token in and a token out: the dearest of each is taken.
const IN: [&str; 4] = [
    "prompt",
    "input_cache_read",
    "input_cache_write",
    "input_cache_write_1h",
];
const OUT: [&str; 2] = ["completion", "internal_reasoning"];
/// Fees of what is never asked for here (pictures, sound), and where another price begins.
const NOT_ASKED: [&str; 7] = [
    "image",
    "image_token",
    "image_output",
    "audio",
    "audio_output",
    "input_audio_cache",
    "min_prompt_tokens",
];

/// `0.000000015` ⇒ 15 000: a price for one token in millionths of a millionth of a dollar.
/// `None` for anything but digits and one point (`-1` is a price that is not told), more than
/// twelve places, or too large.
pub fn pico_of(text: &str) -> Option<u64> {
    let (whole, part) = text.split_once('.').unwrap_or((text, "0"));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let kept = part.trim_end_matches('0');
    if !digits(whole) || !digits(part) || kept.len() > 12 {
        return None;
    }
    format!("{whole}{kept:0<12}").parse().ok()
}

/// The dearest fees in `p` and in what it holds for longer messages. `None`: a fee that is not
/// understood.
fn dearest(p: &Map<String, Value>, m: &mut Model) -> Option<()> {
    for (k, v) in p {
        let fee = match v {
            Value::String(s) => pico_of(s),
            Value::Number(n) => pico_of(&n.to_string()),
            _ => None,
        };
        let k = k.as_str();
        if IN.contains(&k) {
            m.in_pico = m.in_pico.max(fee?);
        } else if OUT.contains(&k) {
            m.out_pico = m.out_pico.max(fee?);
        } else if k == "request" {
            m.request_pico = m.request_pico.max(fee?);
        } else if k == "web_search" {
            m.search_pico = m.search_pico.max(fee?);
        } else if k == "overrides" {
            for o in v.as_array()? {
                dearest(o.as_object()?, m)?;
            }
        } else if k == "discount" {
            // one below nothing would be dearer
            fee?;
        } else if !NOT_ASKED.contains(&k) && fee != Some(0) {
            return None;
        }
    }
    Some(())
}

/// A row of the list as a model that may be picked: it writes text and nothing else, both its
/// prices are there, and every fee is understood.
pub fn model(row: &Value) -> Option<Model> {
    let text = |k: &str| row.get(k).and_then(Value::as_str);
    let id = text("id").filter(|s| (1..=200).contains(&s.len()) && s.is_ascii())?;
    let out = row.pointer("/architecture/output_modalities")?.as_array()?;
    if out.len() != 1 || out[0] != "text" {
        return None;
    }
    let p = row.get("pricing")?.as_object()?;
    if !p.contains_key("prompt") || !p.contains_key("completion") {
        return None;
    }
    let mut m = Model {
        id: id.to_owned(),
        name: text("name").unwrap_or(id).chars().take(200).collect(),
        in_pico: 0,
        out_pico: 0,
        request_pico: 0,
        search_pico: 0,
        context: row.get("context_length").and_then(Value::as_u64),
        tools: row
            .get("supported_parameters")
            .and_then(Value::as_array)
            .is_some_and(|p| p.iter().any(|p| p == "tools")),
    };
    dearest(p, &mut m)?;
    Some(m)
}

/// Every model of the list that may be picked; `None`: it is not a list.
pub fn models(list: &Value) -> Option<Vec<Model>> {
    Some(
        list.get("data")?
            .as_array()?
            .iter()
            .filter_map(model)
            .collect(),
    )
}

impl Model {
    /// Whether anything of it costs money.
    pub fn paid(&self) -> bool {
        self.in_pico > 0 || self.out_pico > 0 || self.request_pico > 0 || self.search_pico > 0
    }

    /// The most a request can cost, in millionths of a dollar, rounded up. A token is taken to be
    /// at least a byte: writing is far from that, and where a rare sign breaks it the cost is
    /// above the hold, which is counted and stops the key. `None`: too large to count.
    pub fn most_micro(&self, body_bytes: usize, messages: usize, max_tokens: u32) -> Option<u64> {
        let tokens = u64::try_from(body_bytes)
            .ok()?
            .checked_add(PER_MESSAGE.checked_mul(u64::try_from(messages).ok()?)?)?
            .checked_add(PER_REQUEST + if self.tools { TOOLS } else { 0 })?;
        let pico = (u128::from(tokens) * u128::from(self.in_pico))
            .checked_add(u128::from(max_tokens) * u128::from(self.out_pico))?
            .checked_add(u128::from(self.request_pico))?
            .checked_add(u128::from(self.search_pico))?;
        u64::try_from(pico.div_ceil(1_000_000)).ok()
    }

    /// The same prices as the request states them (dollars for a million tokens, and for one
    /// request): a company that asks more is not used. A search has no such limit there.
    pub fn max_price(&self) -> Value {
        let dollars = |n: u64, one: u64, places: usize| {
            let text = format!("{}.{:0places$}", n / one, n % one);
            serde_json::from_str::<Value>(&text).unwrap_or(Value::Null)
        };
        json!({
            "prompt": dollars(self.in_pico, 1_000_000, 6),
            "completion": dollars(self.out_pico, 1_000_000, 6),
            "request": dollars(self.request_pico, 1_000_000_000_000, 12),
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // test code: a panic is the failure report
mod tests {
    use super::*;

    fn row(pricing: Value) -> Value {
        json!({"id": "a/b", "name": "B", "context_length": 200_000,
            "architecture": {"output_modalities": ["text"]}, "pricing": pricing})
    }

    #[test]
    fn a_price_is_read_exactly_or_not_at_all() {
        for (t, want) in [
            ("0", Some(0)),
            ("0.000000015", Some(15_000)),
            ("0.000003", Some(3_000_000)),
            ("0.000000000001", Some(1)),
            ("0.0000000000010", Some(1)),
            ("2", Some(2_000_000_000_000)),
            ("0.0000000000001", None),
            ("-1", None),
            ("-0.1", None),
            ("1e-7", None),
            ("", None),
            (".1", None),
            ("1.", None),
            ("0.1.2", None),
            ("99999999", None),
        ] {
            assert_eq!(pico_of(t), want, "reason: wrong_price {t}");
        }
    }

    #[test]
    fn the_dearest_of_each_fee_is_what_counts() {
        let m = model(&row(json!({"prompt": "0.000003", "completion": "0.000015",
            "input_cache_read": "0.0000003", "input_cache_write": "0.0000031",
            "input_cache_write_1h": "0.00000375", "image": "0.0048", "web_search": "0.01", "request": "0", "new_thing": "0", "discount": 0})))
        .unwrap();
        assert_eq!((m.in_pico, m.out_pico), (3_750_000, 15_000_000));
        assert!(m.paid());
        assert_eq!(m.search_pico, 10_000_000_000, "reason: search_not_held_for");
        let read = json!({"prompt": "0", "completion": "0", "input_cache_read": "0.5"});
        assert_eq!(model(&row(read)).unwrap().in_pico, 500_000_000_000);
        let m = model(&row(json!({"prompt": "0.000001", "completion": "0.000002",
            "internal_reasoning": "0.000009",
            "overrides": [{"min_prompt_tokens": 200_000, "prompt": "0.000004"}]})))
        .unwrap();
        assert_eq!(
            (m.in_pico, m.out_pico),
            (4_000_000, 9_000_000),
            "reason: cheaper_taken"
        );
        let free = model(&row(json!({"prompt": "0", "completion": "0"}))).unwrap();
        assert!(!free.paid());
    }

    #[test]
    fn a_model_whose_cost_is_not_understood_cannot_be_picked() {
        for p in [
            json!({"prompt": "0.000001"}),
            json!({"prompt": "-1", "completion": "-1"}),
            json!({"prompt": "0.000001", "completion": null}),
            json!({"prompt": "0.000001", "completion": "0", "per_minute": "0.1"}),
            json!({"prompt": "0.000001", "completion": "0", "tiers": {"a": 1}}),
            json!({"prompt": "0.000001", "completion": "0", "discount": -0.5}),
            json!({"prompt": "0.000001", "completion": "0", "web_search": "?"}),
            json!({"prompt": "0.000001", "completion": "0", "input_cache_read": "-1"}),
            json!({"prompt": "0", "completion": "0", "overrides": [{"prompt": "?"}]}),
            json!({"prompt": "0", "completion": "0", "overrides": {"prompt": "1"}}),
        ] {
            assert_eq!(model(&row(p.clone())), None, "reason: picked {p}");
        }
        let mut draws = row(json!({"prompt": "0", "completion": "0"}));
        draws["architecture"]["output_modalities"] = json!(["text", "image"]);
        assert_eq!(model(&draws), None, "reason: it_makes_pictures");
        let good = row(json!({"prompt": "0", "completion": "0"}));
        let list = json!({"data": [good, draws, 1]});
        assert_eq!(models(&list).unwrap().len(), 1);
        assert_eq!(models(&json!({})), None);
    }

    #[test]
    fn the_most_a_message_can_cost_is_rounded_up() {
        let m = |i, o| Model {
            id: "a".into(),
            name: "a".into(),
            in_pico: i,
            out_pico: o,
            request_pico: 0,
            search_pico: 0,
            context: None,
            tools: false,
        };
        // SPEC-4 §5.2's own example: 60 000 bytes, 12 messages, $3 / $15, 4096 out
        let d = m(3_000_000, 15_000_000);
        assert_eq!(d.most_micro(60_000, 12, 4_096), Some(246_816));
        let with = Model { tools: true, ..d };
        assert_eq!(
            with.most_micro(60_000, 12, 4_096),
            Some(246_816 + 2_048 * 3),
            "reason: tools_not_held_for"
        );
        assert_eq!(m(1, 0).most_micro(0, 0, 0), Some(1), "reason: down");
        assert_eq!(m(0, 0).most_micro(9_999, 9, 99), Some(0));
        let fee = Model {
            request_pico: 5_000_000_000,
            search_pico: 10_000_000_000,
            ..m(0, 0)
        };
        assert!(fee.paid());
        assert_eq!(fee.most_micro(1, 1, 1), Some(15_000));
        let huge = m(u64::MAX, u64::MAX);
        assert_eq!(huge.most_micro(usize::MAX, 1, 1), None);
        assert_eq!(huge.most_micro(1 << 30, 1, u32::MAX), None);
    }

    /// The price sent along is the one held for: a dearer company is turned away.
    #[test]
    fn the_price_sent_is_the_price_held() {
        let m = model(&row(
            json!({"prompt": "0.000003", "completion": "0.0000150001", "request": "0.005"}),
        ))
        .unwrap();
        assert_eq!(
            m.max_price(),
            json!({"completion": 15.0001, "prompt": 3.0, "request": 0.005}),
            "reason: a_dearer_one_may_take_it"
        );
    }
}
