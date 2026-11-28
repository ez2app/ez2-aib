//! An item's own SVG icon, checked before anyone is asked to show it (3e53b
//! PRE-READ-item-card-git-skill r5 M9; DECISION-itemcard-council-ebab8-1128 §十一).
//!
//! Only checked, never rewritten: a file that is not plainly a small drawing is refused whole,
//! and what is shown is the very bytes the owner's fingerprint was given. No entity is expanded,
//! no DOCTYPE, CDATA or processing instruction (but the one `<?xml …?>` at the start) is read.
//! The page shows it only as `<img src="data:image/svg+xml;base64,…">` (M8), where nothing in it
//! runs and nothing is fetched; this check is the second wall, not the first.

/// The largest icon file read.
pub const MAX_BYTES: usize = 32 * 1024;
/// The most elements in one icon.
pub const MAX_ELEMENTS: usize = 2000;
/// The deepest nesting.
pub const MAX_DEPTH: usize = 32;

/// The elements a drawing may use (r5 M9): no script, foreignObject, image, use, a, style, no
/// animate / set (SMIL can turn an href into `javascript:`).
pub const ELEMENTS: &[&str] = &[
    "svg",
    "g",
    "path",
    "circle",
    "rect",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "defs",
    "linearGradient",
    "radialGradient",
    "stop",
    "clipPath",
    "title",
    "desc",
];

/// The attributes: shape, fill, stroke, transform, viewBox, id, gradient and clip-path ones. No
/// `style` (it can hold `url(…)` and more), no `on…`.
pub const ATTRS: &[&str] = &[
    "xmlns",
    "xmlns:xlink",
    "version",
    "viewBox",
    "preserveAspectRatio",
    "width",
    "height",
    "id",
    "d",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "x",
    "y",
    "x1",
    "y1",
    "x2",
    "y2",
    "points",
    "pathLength",
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-dasharray",
    "stroke-dashoffset",
    "opacity",
    "transform",
    "clip-path",
    "clip-rule",
    "clipPathUnits",
    "offset",
    "stop-color",
    "stop-opacity",
    "gradientUnits",
    "gradientTransform",
    "spreadMethod",
    "fx",
    "fy",
    "fr",
    "href",
    "xlink:href",
];

const XMLNS: &str = "http://www.w3.org/2000/svg";
const XLINK: &str = "http://www.w3.org/1999/xlink";

/// A character a person does not see (the M6 list of the skill page, with f163c N1's five).
pub fn is_invisible(c: char) -> bool {
    matches!(c,
        '\u{E0000}'..='\u{E007F}'
        | '\u{200B}'..='\u{200F}'
        | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{2064}'
        | '\u{2066}'..='\u{2069}'
        | '\u{FEFF}'
        | '\u{061C}'
        | '\u{180E}'
        | '\u{00AD}'
        | '\u{2028}'
        | '\u{2029}')
}

/// `#` and an id: what `href` and `url(…)` may point at (inside the same drawing only).
fn local_ref(s: &str) -> bool {
    s.strip_prefix('#').is_some_and(|id| {
        !id.is_empty()
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    })
}

fn name_char(c: u8, first: bool) -> bool {
    c.is_ascii_alphabetic()
        || c == b'_'
        || c == b':'
        || (!first && (c.is_ascii_digit() || c == b'-' || c == b'.'))
}

fn value_ok(name: &str, value: &str) -> Result<(), String> {
    // no entity in a value at all: `&#106;avascript:` is not read as anything
    if value.contains('&') {
        return Err("entity".into());
    }
    let squeezed: String = value
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_control())
        .collect::<String>()
        .to_ascii_lowercase();
    if squeezed.contains("javascript:") || squeezed.contains("data:") {
        return Err("scheme".into());
    }
    match name {
        "xmlns" if value != XMLNS => return Err("xmlns".into()),
        "xmlns:xlink" if value != XLINK => return Err("xmlns".into()),
        "href" | "xlink:href" if !local_ref(value) => return Err("href".into()),
        _ => {}
    }
    // every url(…) points inside the drawing
    let mut rest = squeezed.as_str();
    while let Some(i) = rest.find("url(") {
        let after = &rest[i + 4..];
        let Some(end) = after.find(')') else {
            return Err("url".into());
        };
        if !local_ref(&after[..end]) {
            return Err("url".into());
        }
        rest = &after[end + 1..];
    }
    Ok(())
}

/// Text between tags: only the five plain entities, and nothing but white space outside `<svg>`.
fn text_ok(t: &str, inside: bool) -> Result<(), String> {
    if !inside && !t.trim().is_empty() {
        return Err("text_outside".into());
    }
    let mut rest = t;
    while let Some(i) = rest.find('&') {
        let after = &rest[i..];
        let Some(n) = ["&amp;", "&lt;", "&gt;", "&quot;", "&apos;"]
            .iter()
            .find(|e| after.starts_with(**e))
        else {
            return Err("entity".into());
        };
        rest = &after[n.len()..];
    }
    Ok(())
}

/// Whether `bytes` is a drawing that may be shown (r5 M9), with the reason when not: `too_big`,
/// `not_utf8`, `invisible`, `doctype` (DOCTYPE / ENTITY / CDATA), `pi`, `comment`,
/// `element:<name>`, `attr:<name>`, `attr_twice`, `entity`, `scheme`, `href`, `url`, `xmlns`,
/// `root`, `text_outside`, `too_many`, `too_deep`, `unbalanced`, `broken`.
pub fn check(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > MAX_BYTES {
        return Err("too_big".into());
    }
    let s = std::str::from_utf8(bytes).map_err(|_| "not_utf8".to_string())?;
    let s = s.strip_prefix('\u{FEFF}').unwrap_or(s);
    if s.chars().any(is_invisible) {
        return Err("invisible".into());
    }
    let b = s.as_bytes();
    let mut i = 0;
    let mut stack: Vec<&str> = Vec::new();
    let mut elements = 0usize;
    let mut root_done = false;
    let broken = || "broken".to_string();
    while i < b.len() {
        if b[i] != b'<' {
            let end = s[i..].find('<').map_or(b.len(), |n| i + n);
            text_ok(&s[i..end], !stack.is_empty())?;
            i = end;
            continue;
        }
        let rest = &s[i..];
        if rest.starts_with("<?") {
            // the one xml declaration, first in the file
            if i != 0 || !rest.starts_with("<?xml ") {
                return Err("pi".into());
            }
            let end = rest.find("?>").ok_or_else(broken)?;
            if rest[2..end].contains('<') {
                return Err("pi".into());
            }
            i += end + 2;
            continue;
        }
        if let Some(body) = rest.strip_prefix("<!--") {
            let end = body.find("-->").ok_or_else(broken)?;
            if body[..end].contains("--") {
                return Err("comment".into());
            }
            i += 4 + end + 3;
            continue;
        }
        if rest.starts_with("<!") {
            return Err("doctype".into());
        }
        if let Some(close) = rest.strip_prefix("</") {
            let end = close.find('>').ok_or_else(broken)?;
            let name = close[..end].trim_end();
            if stack.pop() != Some(name) {
                return Err("unbalanced".into());
            }
            if stack.is_empty() {
                root_done = true;
            }
            i += 2 + end + 1;
            continue;
        }
        // a start tag
        let mut j = i + 1;
        while j < b.len() && name_char(b[j], j == i + 1) {
            j += 1;
        }
        let name = &s[i + 1..j];
        if name.is_empty() {
            return Err(broken());
        }
        if !ELEMENTS.contains(&name) {
            return Err(format!("element:{name}"));
        }
        if (stack.is_empty() && (root_done || name != "svg"))
            || (!stack.is_empty() && name == "svg")
        {
            return Err("root".into());
        }
        elements += 1;
        if elements > MAX_ELEMENTS {
            return Err("too_many".into());
        }
        if stack.len() + 1 > MAX_DEPTH {
            return Err("too_deep".into());
        }
        let mut seen: Vec<&str> = Vec::new();
        let closed = loop {
            while j < b.len() && b[j].is_ascii_whitespace() {
                j += 1;
            }
            match b.get(j) {
                None => return Err(broken()),
                Some(b'>') => {
                    j += 1;
                    break false;
                }
                Some(b'/') => {
                    if b.get(j + 1) != Some(&b'>') {
                        return Err(broken());
                    }
                    j += 2;
                    break true;
                }
                Some(_) => {}
            }
            let a0 = j;
            while j < b.len() && name_char(b[j], j == a0) {
                j += 1;
            }
            let attr = &s[a0..j];
            if attr.is_empty() {
                return Err(broken());
            }
            // no `on…` is on the list, whatever its case
            if !ATTRS.contains(&attr) {
                return Err(format!("attr:{attr}"));
            }
            if seen.contains(&attr) {
                return Err("attr_twice".into());
            }
            seen.push(attr);
            while j < b.len() && b[j].is_ascii_whitespace() {
                j += 1;
            }
            if b.get(j) != Some(&b'=') {
                return Err(broken());
            }
            j += 1;
            while j < b.len() && b[j].is_ascii_whitespace() {
                j += 1;
            }
            let q = *b.get(j).ok_or_else(broken)?;
            if q != b'"' && q != b'\'' {
                return Err(broken());
            }
            let v0 = j + 1;
            let len = s[v0..].find(q as char).ok_or_else(broken)?;
            let value = &s[v0..v0 + len];
            if value.contains('<') {
                return Err(broken());
            }
            value_ok(attr, value)?;
            j = v0 + len + 1;
        };
        if closed {
            if stack.is_empty() {
                root_done = true;
            }
        } else {
            stack.push(name);
        }
        i = j;
    }
    if !stack.is_empty() {
        return Err("unbalanced".into());
    }
    if !root_done {
        return Err("root".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<!-- a leaf -->
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24">
  <title>leaf &amp; stem</title>
  <defs><linearGradient id="g1"><stop offset="0" stop-color="#3a3"/></linearGradient>
  <clipPath id="c1"><rect x="0" y="0" width="24" height="24"/></clipPath></defs>
  <g clip-path="url(#c1)" fill="url(#g1)"><path d="M2 22 C 8 2, 20 2, 22 2 Z"/>
  <circle cx="12" cy="12" r="3" stroke="currentColor" stroke-width="2"/></g>
</svg>
"##;

    fn with(inner: &str) -> String {
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">{inner}</svg>"#)
    }

    #[test]
    fn a_plain_drawing_is_taken() {
        assert_eq!(check(OK.as_bytes()), Ok(()));
        let bom = format!("\u{feff}{OK}");
        assert_eq!(check(bom.as_bytes()), Ok(()));
        assert_eq!(check(with("<path d='M0 0h1'/>").as_bytes()), Ok(()));
    }

    /// r5 IC1–IC7, IC9: script, on…, SMIL set, foreignObject, outside links, DOCTYPE / ENTITY,
    /// style and hidden characters are refused whole.
    #[test]
    fn what_could_run_fetch_or_hide_is_refused() {
        for (svg, why) in [
            (with("<script>alert(1)</script>"), "element:script"),
            (with(r#"<rect onload="x()"/>"#), "attr:onload"),
            (with(r#"<rect ONclick="x()"/>"#), "attr:ONclick"),
            (
                with(r#"<set attributeName="href" to="javascript:alert(1)"/>"#),
                "element:set",
            ),
            (with("<animate/>"), "element:animate"),
            (
                with("<foreignObject><p>hi</p></foreignObject>"),
                "element:foreignObject",
            ),
            (
                with(r#"<use href="https://example.com/a.svg#x"/>"#),
                "element:use",
            ),
            (with(r#"<path href="https://example.com/x"/>"#), "href"),
            (with(r##"<path xlink:href="#a b"/>"##), "href"),
            (with(r#"<rect fill="url(https://example.com/x)"/>"#), "url"),
            (with(r#"<rect fill="url( #ok ) url(/x)"/>"#), "url"),
            (with(r#"<rect fill="java&#115;cript:x"/>"#), "entity"),
            (with(r#"<rect fill="JavaScript :x"/>"#), "scheme"),
            (with(r#"<rect fill="da ta:x"/>"#), "scheme"),
            (with("<image/>"), "element:image"),
            (with("<a/>"), "element:a"),
            (with("<style>rect{fill:red}</style>"), "element:style"),
            (with(r#"<rect style="fill:red"/>"#), "attr:style"),
            (with("<title>&xxe;</title>"), "entity"),
            (with("<title><![CDATA[x]]></title>"), "doctype"),
            (
                format!("<!DOCTYPE svg [<!ENTITY a \"b\">]>{}", with("")),
                "doctype",
            ),
            (format!("<!ENTITY a \"b\">{}", with("")), "doctype"),
            (format!("{}<?php x ?>", with("")), "pi"),
            (with("<title>a\u{202e}b</title>"), "invisible"),
            (with("<title>a\u{e0041}b</title>"), "invisible"),
            (with("<title>a\u{200b}b</title>"), "invisible"),
        ] {
            assert_eq!(
                check(svg.as_bytes()),
                Err(why.to_string()),
                "reason: taken {svg}"
            );
        }
    }

    /// r5 IC8 and the shape limits: size, count, depth, one root, balanced, plain UTF-8.
    #[test]
    fn too_big_too_many_too_deep_or_broken_is_refused() {
        let big = with(&format!("<desc>{}</desc>", "x".repeat(MAX_BYTES)));
        assert_eq!(check(big.as_bytes()), Err("too_big".into()));
        let many = with(&"<g/>".repeat(MAX_ELEMENTS));
        assert_eq!(check(many.as_bytes()), Err("too_many".into()));
        assert_eq!(
            check(with(&"<g/>".repeat(MAX_ELEMENTS - 1)).as_bytes()),
            Ok(())
        );
        let deep = with(&format!(
            "{}{}",
            "<g>".repeat(MAX_DEPTH),
            "</g>".repeat(MAX_DEPTH)
        ));
        assert_eq!(check(deep.as_bytes()), Err("too_deep".into()));
        let d = MAX_DEPTH - 1;
        assert_eq!(
            check(with(&format!("{}{}", "<g>".repeat(d), "</g>".repeat(d))).as_bytes()),
            Ok(())
        );
        for (svg, why) in [
            (format!("{}{}", with(""), with("")), "root"),
            ("<g/>".to_string(), "root"),
            (with("<svg/>"), "root"),
            (with("<g>"), "unbalanced"),
            (with("<g></path>"), "unbalanced"),
            (format!("x{}", with("")), "text_outside"),
            (with(r#"<rect x="1" x="2"/>"#), "attr_twice"),
            (with("<!-- a -- b -->"), "comment"),
            (with("<rect x=1/>"), "broken"),
            (String::new(), "root"),
        ] {
            assert_eq!(
                check(svg.as_bytes()),
                Err(why.to_string()),
                "reason: taken {svg}"
            );
        }
        assert_eq!(check(b"<svg>\xff</svg>"), Err("not_utf8".into()));
        let other_ns = r#"<svg xmlns="http://example.com/x"></svg>"#;
        assert_eq!(check(other_ns.as_bytes()), Err("xmlns".into()));
    }
}
