//! What one request of an API seat says, and how its answer is read (OpenRouter's
//! `chat/completions`).
//!
//! - The most it can cost is worked out from the very bytes that are sent ([`Body`]), at the
//!   price the request itself states: a company that asks more, or that cannot keep to the most
//!   it may write, does not get it.
//! - What an answer cost is not guessed. Only what surely never reached a model is free
//!   ([`read`]); a time-out, a broken line or an answer that cannot be read counts as the whole
//!   hold, and is never sent again by itself.
//! - An error inside an answer that says 200 is an error.
//! - What the provider wrote about an error is not passed on, only which kind it was.

use super::price::Model;
use crate::vault::money::{end_of, End};
use serde_json::{json, Value};

/// The largest request, and the largest answer read.
pub const BODY_MAX: usize = 256 * 1024;
pub const ANSWER_MAX: usize = 1024 * 1024;
/// The most a model may write for one request.
pub const MAX_TOKENS: u32 = 4_096;
/// The most characters of an answer that are kept.
pub const TEXT_MAX: usize = 32_000;
/// The longest a tool's arguments may be.
pub const ARGS_MAX: usize = 4 * 1024;

/// A tool the model asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub id: String,
    pub name: String,
    /// JSON text, as the model wrote it.
    pub args: String,
}

/// One line of the conversation that is sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    /// Who the seat is.
    System(String),
    /// Said to the seat.
    To(String),
    /// Said by the seat.
    From(String),
    /// The seat asked for tools.
    Asked(Vec<Call>),
    /// What one of them gave.
    Gave { id: String, text: String },
}

impl Line {
    fn json(&self) -> Value {
        match self {
            Line::System(t) => json!({"role": "system", "content": t}),
            Line::To(t) => json!({"role": "user", "content": t}),
            Line::From(t) => json!({"role": "assistant", "content": t}),
            Line::Asked(c) => json!({"role": "assistant", "content": null,
                "tool_calls": c.iter().map(|c| json!({"id": c.id, "type": "function",
                    "function": {"name": c.name, "arguments": c.args}})).collect::<Vec<_>>()}),
            Line::Gave { id, text } => json!({"role": "tool", "tool_call_id": id, "content": text}),
        }
    }
}

/// A request, and the most it can cost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body {
    bytes: Vec<u8>,
    hold_micro: u64,
}

impl Body {
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }
    /// What must be held before it goes out.
    pub fn hold_micro(&self) -> u64 {
        self.hold_micro
    }
}

/// The two tools: they read the seat's own folder and nothing else.
fn tools() -> Value {
    let tool = |name: &str, about: &str, props: Value, need: Value| {
        json!({"type": "function", "function": {"name": name, "description": about,
            "parameters": {"type": "object", "properties": props, "required": need,
                "additionalProperties": false}}})
    };
    let path = json!({"type": "string"});
    let line = json!({"type": "integer", "minimum": 1});
    json!([
        tool(
            "files_list",
            "List a folder of this conversation's files.",
            json!({"path": path.clone()}),
            json!([])
        ),
        tool(
            "file_read",
            "Read a text file, or some of its lines.",
            json!({"path": path, "start_line": line.clone(), "end_line": line}),
            json!(["path"])
        ),
    ])
}

/// The request for `lines`; `None`: too large, or its cost cannot be counted. `last`: it has to
/// answer now. The tools are named all the same: a conversation that used them has to.
pub fn body(model: &Model, lines: &[Line], last: bool) -> Option<Body> {
    let mut b = json!({
        "model": model.id,
        "messages": lines.iter().map(Line::json).collect::<Vec<_>>(),
        "stream": false,
        "max_tokens": MAX_TOKENS,
        "provider": {
            "max_price": model.max_price(),
            "data_collection": "deny",
            "require_parameters": true,
        },
    });
    if model.tools {
        b["tools"] = tools();
        b["tool_choice"] = json!(if last { "none" } else { "auto" });
        b["parallel_tool_calls"] = json!(false);
    }
    let bytes = serde_json::to_vec(&b).ok()?;
    if bytes.len() > BODY_MAX {
        return None;
    }
    let hold_micro = model.most_micro(bytes.len(), lines.len(), MAX_TOKENS)?;
    Some(Body { bytes, hold_micro })
}

/// Why there is no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// It never got there.
    Offline,
    /// The key is not taken.
    Key,
    /// No money or no limit left at the provider.
    Funds,
    /// No company takes this model at these terms.
    Model,
    /// Too many at once there.
    Busy,
    /// It said an error.
    Error,
    /// It said nothing.
    Empty,
    /// Not known: no answer in time, a broken line, or one that cannot be read.
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// `cut`: the model had more to say, or it was too long to keep.
    Text {
        text: String,
        cut: bool,
    },
    /// It wants tools first.
    Calls(Vec<Call>),
    No(Why),
}

/// How one request ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub said: Said,
    pub end: End,
}

impl Read {
    /// Whether the same may be sent again without asking: only what surely cost nothing and may
    /// go better.
    pub fn may_again(&self) -> bool {
        self.end == End::NotSent && matches!(self.said, Said::No(Why::Offline | Why::Busy))
    }
}

/// `exit`: how the program that sent it ended. `status`: the answer's. `paid`: the model has a
/// price.
pub fn read(exit: Option<i32>, status: u16, body: &[u8], paid: bool) -> Read {
    let no = |why, end| Read {
        said: Said::No(why),
        end,
    };
    match exit {
        Some(0) => {}
        // the name was not found, no connection, no safe line, a certificate that is not theirs:
        // nothing was given to them
        Some(6 | 7 | 35 | 60) => return no(Why::Offline, End::NotSent),
        _ => return no(Why::Unknown, End::Unknown),
    }
    let v = (body.len() <= ANSWER_MAX)
        .then(|| serde_json::from_slice::<Value>(body).ok())
        .flatten();
    let usage = v
        .as_ref()
        .and_then(|v| v.get("usage"))
        .filter(|u| !u.is_null());
    // turned away before a model got it, unless it says what that cost
    let turned = |why| {
        let end = usage.map_or(End::NotSent, |u| end_of(Some(u), paid));
        no(why, end)
    };
    match status {
        200 => {}
        401 => return turned(Why::Key),
        402 | 403 => return turned(Why::Funds),
        404 => return turned(Why::Model),
        429 => return turned(Why::Busy),
        _ => return no(Why::Unknown, end_of(usage, paid)),
    }
    let Some(v) = &v else {
        return no(Why::Unknown, End::Unknown);
    };
    let end = end_of(usage, paid);
    let there = |p: &str| v.pointer(p).is_some_and(|e| !e.is_null());
    let ended = v
        .pointer("/choices/0/finish_reason")
        .and_then(Value::as_str);
    if there("/error") || there("/choices/0/error") || ended == Some("error") {
        return no(Why::Error, end);
    }
    Read {
        said: said(v, ended),
        end,
    }
}

fn said(v: &Value, ended: Option<&str>) -> Said {
    let Some(m) = v.pointer("/choices/0/message") else {
        return Said::No(Why::Empty);
    };
    if let Some(calls) = m.get("tool_calls").and_then(Value::as_array) {
        if !calls.is_empty() {
            let calls: Option<Vec<Call>> = calls.iter().map(call).collect();
            return calls.map_or(Said::No(Why::Error), Said::Calls);
        }
    }
    let all = m.get("content").and_then(Value::as_str).unwrap_or("");
    if all.trim().is_empty() {
        return Said::No(Why::Empty);
    }
    let text: String = all.chars().take(TEXT_MAX).collect();
    Said::Text {
        cut: ended == Some("length") || text.len() < all.len(),
        text,
    }
}

/// `None`: not a call. Arguments that are too long are not kept: what stands for them is not what
/// any tool takes.
fn call(c: &Value) -> Option<Call> {
    let text = |p: &str, max: usize| {
        c.pointer(p)
            .and_then(Value::as_str)
            .filter(|s| s.len() <= max)
            .map(str::to_owned)
    };
    Some(Call {
        id: text("/id", 200).filter(|s| !s.is_empty())?,
        name: text("/function/name", 64)?,
        args: Some(text("/function/arguments", ANSWER_MAX)?)
            .filter(|a| a.len() <= ARGS_MAX)
            .unwrap_or_else(|| json!({"too_long": true}).to_string()),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // test code: a panic is the failure report
mod tests {
    use super::*;

    fn model() -> Model {
        Model {
            id: "a/b".into(),
            name: "B".into(),
            in_pico: 3_000_000,
            out_pico: 15_000_000,
            request_pico: 0,
            search_pico: 0,
            context: None,
            tools: true,
        }
    }

    fn ok(v: &Value) -> Read {
        read(Some(0), 200, v.to_string().as_bytes(), true)
    }

    #[test]
    fn a_request_states_its_price_and_holds_for_its_own_bytes() {
        let lines = [
            Line::System("我是".into()),
            Line::To("hi".into()),
            Line::From("yes".into()),
        ];
        let plain = Model {
            tools: false,
            ..model()
        };
        let b = body(&plain, &lines, false).unwrap();
        let v: Value = serde_json::from_slice(b.bytes()).unwrap();
        assert_eq!(
            v["provider"],
            json!({"max_price": {"prompt": 3.0, "completion": 15.0, "request": 0.0},
                "data_collection": "deny", "require_parameters": true}),
            "reason: any_price"
        );
        assert_eq!(v["max_tokens"], 4096, "reason: no_most");
        assert_eq!(v["stream"], false);
        assert_eq!(v["messages"][0]["role"], "system");
        assert_eq!(v["messages"][2]["role"], "assistant");
        assert!(v.get("tools").is_none());
        let most = |m: &Model, b: &Body| m.most_micro(b.bytes().len(), 3, 4_096).unwrap();
        assert_eq!(b.hold_micro(), most(&plain, &b), "reason: held_for_another");
        let t = body(&model(), &lines, false).unwrap();
        assert_eq!(t.hold_micro(), most(&model(), &t));
        let v: Value = serde_json::from_slice(t.bytes()).unwrap();
        assert_eq!(v["tools"].as_array().unwrap().len(), 2);
        assert_eq!(v["parallel_tool_calls"], false);
        assert_eq!(v["tool_choice"], "auto");
        let last = body(&model(), &lines, true).unwrap();
        let v: Value = serde_json::from_slice(last.bytes()).unwrap();
        assert_eq!(v["tool_choice"], "none", "reason: tools_to_the_last");
        assert_eq!(v["tools"].as_array().unwrap().len(), 2);
        let long = Line::To("a".repeat(BODY_MAX));
        assert_eq!(body(&model(), &[long], false), None, "reason: too_large");
    }

    #[test]
    fn tools_asked_for_and_what_they_gave_go_back_as_they_came() {
        let c = Call {
            id: "c1".into(),
            name: "file_read".into(),
            args: "{\"path\":\"a\"}".into(),
        };
        let gave = Line::Gave {
            id: "c1".into(),
            text: "x".into(),
        };
        let b = body(&model(), &[Line::Asked(vec![c.clone()]), gave], false).unwrap();
        let v: Value = serde_json::from_slice(b.bytes()).unwrap();
        assert_eq!(v["messages"][1]["tool_call_id"], "c1");
        let back = json!({"choices": [{"message": v["messages"][0]}],
            "usage": {"cost": 0.001, "total_tokens": 5}});
        assert_eq!(ok(&back).said, Said::Calls(vec![c]));
        for bad in [
            json!([{"id": "", "function": {"name": "a", "arguments": ""}}]),
            json!([{"id": "c", "function": {"name": "a"}}]),
        ] {
            let v = json!({"choices": [{"message": {"tool_calls": bad}}]});
            assert_eq!(ok(&v).said, Said::No(Why::Error));
        }
        let long = json!([{"id": "c", "function": {"name": "a", "arguments": "a".repeat(4_097)}}]);
        let v = json!({"choices": [{"message": {"tool_calls": long}}]});
        let Said::Calls(c) = ok(&v).said else {
            panic!("reason: the_whole_answer_is_lost")
        };
        assert_eq!(c[0].args, "{\"too_long\":true}");
    }

    #[test]
    fn what_surely_never_got_there_is_free_and_nothing_else_is() {
        for exit in [6, 7, 35, 60] {
            let r = read(Some(exit), 0, b"", true);
            assert_eq!(r.end, End::NotSent, "reason: charged_for_nothing {exit}");
            assert!(r.may_again());
        }
        for (exit, status, body) in [
            (Some(28), 0, ""),
            (Some(56), 200, "{\"choices\":["),
            (Some(63), 200, ""),
            (None, 0, ""),
            (Some(0), 200, "{\"choices\":["),
            (Some(0), 200, ""),
            (Some(0), 500, "{}"),
            (Some(0), 502, "<html>"),
            (Some(0), 400, "{}"),
            (Some(0), 0, ""),
        ] {
            let r = read(exit, status, body.as_bytes(), true);
            assert_eq!(
                r,
                Read {
                    said: Said::No(Why::Unknown),
                    end: End::Unknown
                },
                "reason: taken_as_free {exit:?} {status}"
            );
            assert!(!r.may_again(), "reason: sent_twice");
        }
        let r = read(Some(0), 502, b"{\"usage\":{\"cost\":0.5}}", true);
        assert_eq!(r.end, End::Reported(500_000));
    }

    #[test]
    fn one_turned_away_is_free_unless_it_says_otherwise() {
        for (status, why) in [
            (401, Why::Key),
            (402, Why::Funds),
            (403, Why::Funds),
            (404, Why::Model),
            (429, Why::Busy),
        ] {
            let r = read(Some(0), status, b"{\"error\":{}}", true);
            assert_eq!((r.said.clone(), r.end), (Said::No(why), End::NotSent));
            assert_eq!(r.may_again(), status == 429, "reason: again {status}");
            let r = read(Some(0), status, b"{\"usage\":{\"cost\":0.5}}", true);
            assert_eq!(r.end, End::Reported(500_000), "reason: cost_not_counted");
            assert!(!r.may_again(), "reason: paid_twice");
            let r = read(Some(0), status, b"{\"usage\":null}", true);
            assert_eq!(r.end, End::NotSent);
        }
    }

    #[test]
    fn an_error_inside_a_good_answer_is_an_error() {
        let usage = json!({"cost": 0.002, "total_tokens": 7});
        for v in [
            json!({"error": {"code": 502, "message": "x"}, "usage": usage}),
            json!({"choices": [{"error": {"code": 429}, "message": {"content": "half"}}],
                "usage": usage}),
            json!({"choices": [{"finish_reason": "error", "message": {"content": "half"}}],
                "usage": usage}),
        ] {
            let r = ok(&v);
            assert_eq!(r.said, Said::No(Why::Error), "reason: taken_as_said {v}");
            assert_eq!(r.end, End::Reported(2_000));
            assert!(!r.may_again(), "reason: sent_twice");
        }
        assert_eq!(ok(&json!({"error": {}})).end, End::Unknown);
    }

    #[test]
    fn an_answer_is_its_text_and_says_when_it_was_cut() {
        let v = |text: &str, why: &str| {
            json!({"choices": [{"finish_reason": why, "message": {"content": text}}],
                "error": null, "usage": {"cost": 0.0001, "total_tokens": 3}})
        };
        let r = ok(&v("好", "stop"));
        assert_eq!(r.end, End::Reported(100));
        let text = |t: &str, cut| Said::Text {
            text: t.into(),
            cut,
        };
        assert_eq!(r.said, text("好", false));
        assert_eq!(ok(&v("好", "length")).said, text("好", true));
        let long = "字".repeat(TEXT_MAX);
        assert_eq!(ok(&v(&long, "stop")).said, text(&long, false));
        assert_eq!(
            ok(&v(&format!("{long}字"), "stop")).said,
            text(&long, true),
            "reason: cut_and_not_said"
        );
        assert_eq!(ok(&v(" \n", "stop")).said, Said::No(Why::Empty));
        assert_eq!(ok(&json!({})).said, Said::No(Why::Empty));
        let huge = v(&"a".repeat(ANSWER_MAX), "stop").to_string();
        assert_eq!(
            read(Some(0), 200, huge.as_bytes(), true).said,
            Said::No(Why::Unknown)
        );
    }
}
