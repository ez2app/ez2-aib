//! The custom slot icons' SVG cleaner (DESIGN-r40-ai-slots §9, 9ad07 12-16; Andy 01:4x 「要支援
//! svg 動畫」). aibd keeps an icon only as this makes it, never the bytes it was given:
//!
//! - Only SVG: UTF-8, at most [`MAX`] bytes in and out, one root `<svg>` with a `viewBox` of four
//!   numbers (a positive width and height). A `<!DOCTYPE>` / `<!ENTITY>`, a CDATA section, a
//!   processing instruction other than the `<?xml …?>` declaration, an entity other than the five
//!   of XML and `&#…;`, or a document that is not well formed is refused, with its reason.
//! - Elements by a list ([`ELEMENTS`]); any other (script, foreignObject, iframe, object, embed,
//!   a, image, a prefixed `svg:script` …) goes with all it holds. Attributes by a list
//!   ([`ATTRS`]): `on…`, `style` and any prefixed one but `xlink:href` go. `href` /
//!   `xlink:href` only `#id`; any value with a `url(` not `url(#id)`, or `javascript:`,
//!   `vbscript:` or `data:` in it, goes.
//! - SMIL (`animate`, `animateTransform`, `animateMotion`, `set`) is kept, but only on an
//!   attribute of [`ANIMATED`] (never `href`, an `on…` or `style`).
//! - `<style>` is kept when it is text only and its CSS has no `\`, no at-rule but `@keyframes` /
//!   `@media`, no `url(` but `url(#id)`, no `image-set(` / `expression(` / `-moz-binding`;
//!   otherwise it goes, whole.
//! - Two copies ([`Clean`]): `moving` as cleaned, and `still` without SMIL, `@keyframes` or an
//!   `animation…` property (9ad07 12-16 line 49: an SVG in an `<img>` cannot be stopped by the
//!   page, so the page shows `still` whenever the icon is not to move).
//!
//! Every copy is written by aibd from what it read: the root's `xmlns` is aibd's, values and text
//! are escaped again, comments go. Nothing is fetched or run; no Command, no timer.

/// The most bytes an icon is, before and after cleaning (§9: 32 KB).
pub const MAX: usize = 32 * 1024;
/// The deepest an icon nests.
const DEPTH_MAX: usize = 32;

/// The elements kept.
pub const ELEMENTS: &[&str] = &[
    "svg",
    "g",
    "defs",
    "symbol",
    "use",
    "title",
    "desc",
    "path",
    "circle",
    "ellipse",
    "rect",
    "line",
    "polyline",
    "polygon",
    "text",
    "tspan",
    "linearGradient",
    "radialGradient",
    "stop",
    "clipPath",
    "mask",
    "style",
    "animate",
    "animateTransform",
    "animateMotion",
    "mpath",
    "set",
];

/// SMIL: kept in `moving`, gone from `still`.
const SMIL: &[&str] = &["animate", "animateTransform", "animateMotion", "set"];

/// The elements whose text is kept (`style` is read as CSS).
const TEXT_IN: &[&str] = &["title", "desc", "text", "tspan"];

/// The attributes kept.
pub const ATTRS: &[&str] = &[
    "viewBox",
    "width",
    "height",
    "preserveAspectRatio",
    "version",
    "id",
    "class",
    "transform",
    "fill",
    "fill-opacity",
    "fill-rule",
    "clip-rule",
    "clip-path",
    "mask",
    "stroke",
    "stroke-width",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-opacity",
    "stroke-miterlimit",
    "opacity",
    "display",
    "visibility",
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
    "dx",
    "dy",
    "fx",
    "fy",
    "points",
    "pathLength",
    "offset",
    "stop-color",
    "stop-opacity",
    "gradientUnits",
    "gradientTransform",
    "spreadMethod",
    "clipPathUnits",
    "maskUnits",
    "maskContentUnits",
    "font-size",
    "font-family",
    "font-weight",
    "text-anchor",
    "dominant-baseline",
    "href",
    "xlink:href",
    "attributeName",
    "attributeType",
    "type",
    "from",
    "to",
    "by",
    "values",
    "keyTimes",
    "keySplines",
    "keyPoints",
    "calcMode",
    "dur",
    "begin",
    "end",
    "repeatCount",
    "repeatDur",
    "restart",
    "additive",
    "accumulate",
    "rotate",
    "path",
    "min",
    "max",
];

/// The attributes SMIL may change.
pub const ANIMATED: &[&str] = &[
    "transform",
    "opacity",
    "fill",
    "fill-opacity",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "stroke-dasharray",
    "stroke-dashoffset",
    "display",
    "visibility",
    "d",
    "points",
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
    "width",
    "height",
    "offset",
    "stop-color",
    "stop-opacity",
    "gradientTransform",
];

/// An icon aibd keeps: the cleaned copy, its still copy and what was taken out (one line each).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clean {
    pub moving: String,
    pub still: String,
    pub dropped: Vec<String>,
}

/// Why an icon is refused (the API's `reason`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Refused(pub &'static str);

#[derive(Debug)]
enum Node {
    El(El),
    Text(String),
}

#[derive(Debug)]
struct El {
    name: String,
    attrs: Vec<(String, String)>,
    kids: Vec<Node>,
}

/// Clean one icon (see the module).
pub fn clean(b: &[u8]) -> Result<Clean, Refused> {
    if b.len() > MAX {
        return Err(Refused("too_big"));
    }
    let s = std::str::from_utf8(b).map_err(|_| Refused("not_utf8"))?;
    let root = parse(s)?;
    if root.name != "svg" {
        return Err(Refused("not_svg"));
    }
    if !root
        .attrs
        .iter()
        .any(|(k, v)| k == "viewBox" && view_box_ok(v))
    {
        return Err(Refused("no_viewbox"));
    }
    let mut dropped = Vec::new();
    let moving = write_root(&root, false, &mut dropped);
    let still = write_root(&root, true, &mut Vec::new());
    if moving.len() > MAX {
        return Err(Refused("too_big"));
    }
    Ok(Clean {
        moving,
        still,
        dropped,
    })
}

/// Four numbers, the last two above 0.
fn view_box_ok(v: &str) -> bool {
    let n: Vec<f64> = v
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|x| !x.is_empty())
        .map(|x| x.parse::<f64>().unwrap_or(f64::NAN))
        .collect();
    n.len() == 4 && n.iter().all(|x| x.is_finite()) && n[2] > 0.0 && n[3] > 0.0
}

// ---- reading ----

struct Reader<'a> {
    s: &'a str,
    i: usize,
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a str {
        &self.s[self.i..]
    }
    fn eat(&mut self, p: &str) -> bool {
        if self.rest().starts_with(p) {
            self.i += p.len();
            true
        } else {
            false
        }
    }
    fn ws(&mut self) -> usize {
        let n = self.rest().len()
            - self
                .rest()
                .trim_start_matches([' ', '\t', '\r', '\n'])
                .len();
        self.i += n;
        n
    }
    fn name(&mut self) -> Result<String, Refused> {
        let r = self.rest();
        let n = r
            .char_indices()
            .find(|&(_, c)| !(c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '-' | '.')))
            .map_or(r.len(), |(k, _)| k);
        let name = &r[..n];
        if !name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            return Err(Refused("not_well_formed"));
        }
        self.i += n;
        Ok(name.to_string())
    }
    /// Skip the comments, the `<?xml …?>` declaration (`decl`) and white space; refuse the rest of
    /// what is not an element or text.
    fn misc(&mut self, decl: bool) -> Result<(), Refused> {
        loop {
            let r = self.rest();
            if let Some(body) = r.strip_prefix("<!--") {
                let end = body.find("-->").ok_or(Refused("not_well_formed"))?;
                self.i += 4 + end + 3;
            } else if r.starts_with("<![CDATA[") {
                return Err(Refused("cdata"));
            } else if r.starts_with("<!") {
                return Err(Refused("doctype"));
            } else if r.starts_with("<?") {
                let declaration = r.starts_with("<?xml")
                    && r[5..].starts_with([' ', '\t', '\r', '\n'])
                    && decl
                    && self.i == 0;
                if !declaration {
                    return Err(Refused("processing_instruction"));
                }
                let end = r.find("?>").ok_or(Refused("not_well_formed"))?;
                self.i += end + 2;
            } else if !(decl && self.ws() > 0) {
                return Ok(());
            }
        }
    }
}

/// The one element of `s` (comments, white space and an `<?xml` declaration around it).
fn parse(s: &str) -> Result<El, Refused> {
    let mut r = Reader { s, i: 0 };
    r.misc(true)?;
    if !r.eat("<") {
        return Err(Refused("not_svg"));
    }
    let root = element(&mut r, 0)?;
    loop {
        r.misc(false)?;
        if r.ws() == 0 {
            break;
        }
    }
    if !r.rest().is_empty() {
        return Err(Refused("not_well_formed"));
    }
    Ok(root)
}

/// An element, its `<` read.
fn element(r: &mut Reader, depth: usize) -> Result<El, Refused> {
    if depth > DEPTH_MAX {
        return Err(Refused("too_deep"));
    }
    let name = r.name()?;
    let mut attrs: Vec<(String, String)> = Vec::new();
    loop {
        let spaced = r.ws() > 0;
        if r.eat("/>") {
            return Ok(El {
                name,
                attrs,
                kids: Vec::new(),
            });
        }
        if r.eat(">") {
            break;
        }
        if !spaced {
            return Err(Refused("not_well_formed"));
        }
        let k = r.name()?;
        r.ws();
        if !r.eat("=") {
            return Err(Refused("not_well_formed"));
        }
        r.ws();
        let q = if r.eat("\"") {
            '"'
        } else if r.eat("'") {
            '\''
        } else {
            return Err(Refused("not_well_formed"));
        };
        let end = r.rest().find(q).ok_or(Refused("not_well_formed"))?;
        let raw = &r.rest()[..end];
        if raw.contains('<') {
            return Err(Refused("not_well_formed"));
        }
        let v = unescape(raw)?;
        r.i += end + 1;
        if attrs.iter().any(|(a, _)| *a == k) {
            return Err(Refused("not_well_formed"));
        }
        attrs.push((k, v));
    }
    let mut kids = Vec::new();
    loop {
        r.misc(false)?;
        let rest = r.rest();
        if rest.is_empty() {
            return Err(Refused("not_well_formed"));
        }
        if r.eat("</") {
            let end = r.name()?;
            r.ws();
            if end != name || !r.eat(">") {
                return Err(Refused("not_well_formed"));
            }
            return Ok(El { name, attrs, kids });
        }
        if r.eat("<") {
            kids.push(Node::El(element(r, depth + 1)?));
            continue;
        }
        let n = rest.find('<').unwrap_or(rest.len());
        let raw = &rest[..n];
        r.i += n;
        kids.push(Node::Text(unescape(raw)?));
    }
}

/// XML's five entities and `&#…;`; any other refused.
fn unescape(raw: &str) -> Result<String, Refused> {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(k) = rest.find('&') {
        out.push_str(&rest[..k]);
        let tail = &rest[k + 1..];
        let end = tail.find(';').ok_or(Refused("entity"))?;
        let ent = &tail[..end];
        let c = match ent {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let n = if let Some(h) = ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X")) {
                    u32::from_str_radix(h, 16).ok()
                } else if let Some(d) = ent.strip_prefix('#') {
                    d.parse::<u32>().ok()
                } else {
                    None
                };
                n.and_then(char::from_u32)
                    .filter(|c| *c != '\0')
                    .ok_or(Refused("entity"))?
            }
        };
        out.push(c);
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

// ---- writing ----

fn write_root(root: &El, still: bool, dropped: &mut Vec<String>) -> String {
    let mut out = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\"",
    );
    attrs_of(root, &mut out, dropped);
    out.push('>');
    for k in &root.kids {
        node(k, "svg", still, &mut out, dropped);
    }
    out.push_str("</svg>");
    out
}

fn node(n: &Node, parent: &str, still: bool, out: &mut String, dropped: &mut Vec<String>) {
    let el = match n {
        Node::Text(t) => {
            if TEXT_IN.contains(&parent) {
                if value_ok(t) {
                    escape(t, false, out);
                } else {
                    dropped.push(format!("text in {parent}"));
                }
            }
            return;
        }
        Node::El(el) => el,
    };
    let name = el.name.as_str();
    if !ELEMENTS.contains(&name) || name == "svg" {
        dropped.push(format!("element {name}"));
        return;
    }
    if SMIL.contains(&name) {
        let to = el.attrs.iter().find(|(k, _)| k == "attributeName");
        let ok = match to {
            Some((_, v)) => ANIMATED.contains(&v.as_str()),
            None => name == "animateMotion",
        };
        if !ok {
            dropped.push(format!("element {name} (it changes no attribute it may)"));
            return;
        }
        if still {
            return;
        }
    }
    if name == "style" {
        let mut css = String::new();
        for k in &el.kids {
            match k {
                Node::Text(t) => css.push_str(t),
                Node::El(e) => {
                    dropped.push(format!("element style (it holds {})", e.name));
                    return;
                }
            }
        }
        // aeb5c 12-16 M: what is checked is what is written; a comment is a space first, so
        // `ur/**/l(` is never joined into a url after the check
        let css = without_comments(&css);
        if let Err(why) = css_ok(&css) {
            dropped.push(format!("element style ({why})"));
            return;
        }
        let css = if still { without_motion(&css) } else { css };
        out.push_str("<style>");
        escape(&css, false, out);
        out.push_str("</style>");
        return;
    }
    out.push('<');
    out.push_str(name);
    attrs_of(el, out, dropped);
    if el.kids.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    for k in &el.kids {
        node(k, name, still, out, dropped);
    }
    out.push_str("</");
    out.push_str(name);
    out.push('>');
}

fn attrs_of(el: &El, out: &mut String, dropped: &mut Vec<String>) {
    for (k, v) in &el.attrs {
        if el.name == "svg" && (k == "xmlns" || k == "xmlns:xlink") {
            continue;
        }
        let ok = ATTRS.contains(&k.as_str())
            && value_ok(v)
            && match k.as_str() {
                "href" | "xlink:href" => id_ref(v),
                "id" => v
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')),
                _ => true,
            };
        if !ok {
            dropped.push(format!("attribute {k} of {}", el.name));
            continue;
        }
        out.push(' ');
        out.push_str(k);
        out.push_str("=\"");
        escape(v, true, out);
        out.push('"');
    }
}

/// `#` and an id.
fn id_ref(v: &str) -> bool {
    v.strip_prefix('#').is_some_and(|id| {
        !id.is_empty()
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    })
}

/// No `javascript:` / `vbscript:` / `data:` (spaces and controls left out), every `url(` a
/// `url(#…)`.
fn value_ok(v: &str) -> bool {
    let flat: String = v
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_control())
        .flat_map(char::to_lowercase)
        .collect();
    !["javascript:", "vbscript:", "data:"]
        .iter()
        .any(|p| flat.contains(p))
        && urls_inside(&flat)
}

/// Every `url(` of `flat` (lowercase, no spaces) is `url(#`, `url('#` or `url("#`.
fn urls_inside(flat: &str) -> bool {
    flat.match_indices("url(").all(|(k, _)| {
        let after = flat[k + 4..].trim_start_matches(['\'', '"']);
        after.starts_with('#')
    })
}

/// The CSS of a `<style>` (see the module); `Err` says why it goes.
fn css_ok(css: &str) -> Result<(), &'static str> {
    let flat: String = css
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_control())
        .flat_map(char::to_lowercase)
        .collect();
    if flat.contains('\\') {
        return Err("css_escape");
    }
    for (k, _) in flat.match_indices('@') {
        let at = &flat[k + 1..];
        if !(at.starts_with("keyframes")
            || at.starts_with("-webkit-keyframes")
            || at.starts_with("media"))
        {
            return Err(if at.starts_with("import") {
                "css_import"
            } else {
                "css_at_rule"
            });
        }
    }
    if !urls_inside(&flat)
        || ["image-set(", "image(", "cross-fade(", "element(", "src("]
            .iter()
            .any(|p| flat.contains(p))
    {
        return Err("css_url");
    }
    if [
        "expression(",
        "javascript:",
        "vbscript:",
        "-moz-binding",
        "behavior:",
    ]
    .iter()
    .any(|p| flat.contains(p))
    {
        return Err("css_script");
    }
    Ok(())
}

/// `css` with each `/* … */` comment (an unclosed one to the end) a space: nothing it split is
/// joined (aeb5c 12-16 M), and `animation/**/:` is a property the still copy sees (L1).
fn without_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(k) = rest.find("/*") {
        out.push_str(&rest[..k]);
        out.push(' ');
        rest = rest[k + 2..]
            .find("*/")
            .map_or("", |e| &rest[k + 2 + e + 2..]);
    }
    out.push_str(rest);
    out
}

/// `css` without its `@keyframes` blocks and `animation…` properties (the still copy).
fn without_motion(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    loop {
        let lower = rest.to_ascii_lowercase();
        let at = ["@keyframes", "@-webkit-keyframes"]
            .iter()
            .filter_map(|p| lower.find(p))
            .min();
        let Some(at) = at else {
            out.push_str(rest);
            break;
        };
        out.push_str(&rest[..at]);
        // the block from its `{` to the `}` that closes it
        let tail = &rest[at..];
        let Some(open) = tail.find('{') else {
            break;
        };
        let mut depth = 0usize;
        let mut end = tail.len();
        for (k, c) in tail[open..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = open + k + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        rest = &tail[end..];
    }
    static ANIMATION: std::sync::OnceLock<Option<regex::Regex>> = std::sync::OnceLock::new();
    match ANIMATION
        .get_or_init(|| regex::Regex::new(r"(?i)(-webkit-)?animation(-[a-z-]+)?\s*:[^;{}]*;?").ok())
    {
        Some(re) => re.replace_all(&out, "").into_owned(),
        None => String::new(),
    }
}

fn escape(s: &str, attr: bool, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' if attr => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // test code: a panic is the failure report
    use super::*;

    const HEAD: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 16 16">"#;
    const RECT: &str = r##"<rect width="16" height="16" fill="#d4a63a"/>"##;

    fn icon(inner: &str) -> String {
        format!("{HEAD}{RECT}{inner}</svg>")
    }

    fn moving(s: &str) -> String {
        clean(s.as_bytes()).unwrap().moving
    }

    /// §9 and aeb5c's corpus: what runs, loads or links goes; the rect stays.
    #[test]
    fn what_runs_or_loads_is_taken_out() {
        for (case, inner, gone) in [
            ("script", "<script>alert(1)</script>", "script"),
            ("script_upper", "<SCRIPT>alert(1)</SCRIPT>", "alert"),
            (
                "script_ns",
                r#"<svg:script xmlns:svg="http://www.w3.org/2000/svg">alert(1)</svg:script>"#,
                "alert",
            ),
            (
                "onclick",
                r#"<rect width="1" height="1" onclick="alert(1)"/>"#,
                "onclick",
            ),
            (
                "onbegin",
                r#"<animate attributeName="x" dur="1s" onbegin="alert(1)"/>"#,
                "onbegin",
            ),
            (
                "foreign",
                r#"<foreignObject width="1" height="1"><div xmlns="http://www.w3.org/1999/xhtml">x</div></foreignObject>"#,
                "foreignObject",
            ),
            ("iframe", r#"<iframe src="https://evil.example/"/>"#, "evil"),
            ("embed", r#"<embed src="https://evil.example/x"/>"#, "evil"),
            (
                "object",
                r#"<object data="https://evil.example/x"/>"#,
                "evil",
            ),
            (
                "a",
                r#"<a href="https://evil.example/"><circle r="1"/></a>"#,
                "evil",
            ),
            (
                "use",
                r#"<use xlink:href="https://evil.example/s.svg#x"/>"#,
                "evil",
            ),
            (
                "entity_js",
                r#"<use href="&#106;avascript:alert(1)"/>"#,
                "avascript",
            ),
            (
                "image",
                r#"<image href="https://evil.example/t.png" width="1" height="1"/>"#,
                "evil",
            ),
            (
                "import",
                r#"<style>@import url("https://evil.example/x.css");</style>"#,
                "import",
            ),
            (
                "import_bare",
                r#"<style>@import "//evil.example/x.css";</style>"#,
                "import",
            ),
            (
                "url_css",
                "<style>rect{fill:url(//evil.example/f.svg#p)}</style>",
                "evil",
            ),
            (
                "url_attr",
                r#"<circle r="1" fill="url(https://evil.example/f.svg#p)"/>"#,
                "evil",
            ),
            (
                "set_href",
                r#"<set attributeName="href" to="javascript:alert(1)"/>"#,
                "javascript",
            ),
            (
                "animate_xlink",
                r##"<use xlink:href="#a"><animate attributeName="xlink:href" values="https://evil.example/s.svg#x" dur="1s"/></use>"##,
                "evil",
            ),
            // 9ad07 12-16 (1): a SMIL value is read as any other
            (
                "smil_to_url",
                r#"<set attributeName="fill" to="url(https://evil.example/p)"/>"#,
                "evil",
            ),
            (
                "smil_from_js",
                r#"<animate attributeName="fill" from="javascript:x" to="red" dur="1s"/>"#,
                "javascript",
            ),
            (
                "smil_by_url",
                r#"<animate attributeName="fill" by="url(//evil.example/p)" dur="1s"/>"#,
                "evil",
            ),
            (
                "url_split",
                "<style>rect{fill:ur/**/l(//evil.example/x.svg#a)}</style>",
                "evil",
            ),
            (
                "js_value",
                r#"<animate attributeName="fill" values="javascript:alert(1)" dur="1s"/>"#,
                "javascript",
            ),
            (
                "style_attr",
                r#"<circle r="1" style="fill:red"/>"#,
                "style=",
            ),
            (
                "data_href",
                r#"<use href="data:image/svg+xml,x"/>"#,
                "data:",
            ),
        ] {
            let c = clean(icon(inner).as_bytes()).unwrap();
            assert!(!c.moving.contains(gone), "reason: kept {case} {}", c.moving);
            assert!(
                c.moving.contains(RECT),
                "reason: rect_lost {case} {}",
                c.moving
            );
            assert!(!c.dropped.is_empty(), "reason: unsaid {case}");
        }
    }

    /// What cannot be read safely is refused with its reason.
    #[test]
    fn what_cannot_be_read_is_refused_with_its_reason() {
        let big = icon(&format!("<!--{}-->", "x".repeat(MAX)));
        for (case, s, why) in [
            (
                "xxe",
                format!(
                    r#"<?xml version="1.0"?><!DOCTYPE svg [<!ENTITY x SYSTEM "file:///etc/passwd">]>{HEAD}<text>&x;</text></svg>"#
                ),
                "doctype",
            ),
            ("entity", format!("{HEAD}<text>&x;</text></svg>"), "entity"),
            (
                "stylesheet",
                format!(r#"<?xml-stylesheet href="https://evil.example/x.css"?>{HEAD}</svg>"#),
                "processing_instruction",
            ),
            (
                "pi_inside",
                format!(r#"{HEAD}<?xml-stylesheet href="x"?></svg>"#),
                "processing_instruction",
            ),
            (
                "cdata",
                format!("{HEAD}<style><![CDATA[rect{{}}]]></style></svg>"),
                "cdata",
            ),
            (
                "no_viewbox",
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="16"></svg>"#.into(),
                "no_viewbox",
            ),
            (
                "flat_viewbox",
                r#"<svg viewBox="0 0 16 0"></svg>"#.into(),
                "no_viewbox",
            ),
            ("not_svg", "<html><body></body></html>".into(), "not_svg"),
            ("text", "hello".into(), "not_svg"),
            ("too_big", big, "too_big"),
            ("unclosed", format!("{HEAD}<g>"), "not_well_formed"),
            (
                "crossed",
                format!("{HEAD}<g><rect></g></rect></svg>"),
                "not_well_formed",
            ),
            (
                "twice",
                format!("{HEAD}<rect x=\"1\" x=\"2\"/></svg>"),
                "not_well_formed",
            ),
            (
                "two_roots",
                format!("{HEAD}</svg><svg viewBox=\"0 0 1 1\"></svg>"),
                "not_well_formed",
            ),
        ] {
            assert_eq!(
                clean(s.as_bytes()).err(),
                Some(Refused(why)),
                "reason: not_refused {case}"
            );
        }
        assert_eq!(clean(&[0xff, 0xfe]).err(), Some(Refused("not_utf8")));
    }

    /// aeb5c's good four and b58db's built-in icons' set: kept, SMIL, @keyframes and #refs too.
    #[test]
    fn a_good_icon_keeps_its_motion_and_inner_links() {
        let rotate = icon(
            r#"<g><animateTransform attributeName="transform" type="rotate" from="0 8 8" to="360 8 8" dur="2s" repeatCount="indefinite"/></g>"#,
        );
        assert!(moving(&rotate).contains(r#"<animateTransform attributeName="transform""#));
        let frames = icon("<style>@keyframes p{from{opacity:1}to{opacity:.3}}.a{transform-box:fill-box;transform-origin:center;animation:p 1s infinite alternate;animation-delay:.2s}@media (prefers-reduced-motion:reduce){*{animation:none!important}}</style>");
        let m = moving(&frames);
        assert!(
            m.contains("@keyframes p{") && m.contains("prefers-reduced-motion"),
            "reason: keyframes_lost {m}"
        );
        let inner = icon(
            r##"<defs><linearGradient id="g"><stop offset="0" stop-color="#d4a63a"/></linearGradient><path id="d" d="M0 0h8v8z"/></defs><circle r="1" fill="url(#g)"/><use href="#d"/><use xlink:href="#d"/>"##,
        );
        let m = moving(&inner);
        for keep in ["url(#g)", r##"href="#d""##, r##"xlink:href="#d""##] {
            assert!(m.contains(keep), "reason: inner_lost {keep} {m}");
        }
        let set = icon(r#"<set attributeName="opacity" to="0.5" begin="1s"/>"#);
        assert!(moving(&set).contains("<set attributeName=\"opacity\""));
        // b58db 12-16: the tags and attributes the 16 built-in icons use
        let b58db = format!(
            "{HEAD}<style>.a{{stroke-dashoffset:4;opacity:.5}}</style><g class=\"a b\"><path d=\"M0 0\" fill=\"none\" stroke=\"#fff\" stroke-width=\"1.5\" stroke-linecap=\"round\" stroke-linejoin=\"round\" stroke-dasharray=\"2 2\"/><circle cx=\"8\" cy=\"8\" r=\"2\"/><rect x=\"1\" y=\"1\" rx=\"1\" width=\"2\" height=\"2\"/><line x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"/><polyline points=\"0,0 1,1\"/></g></svg>"
        );
        let c = clean(b58db.as_bytes()).unwrap();
        assert!(
            c.dropped.is_empty(),
            "reason: built_in_dropped {:?}",
            c.dropped
        );
    }

    /// 9ad07 12-16: the still copy has no SMIL, no @keyframes and no animation property; the
    /// shapes stay.
    #[test]
    fn the_still_copy_does_not_move() {
        let s = icon(
            r#"<style>@keyframes p{0%{opacity:1}100%{opacity:.3}}rect{fill:#fff;animation:p 1s infinite;Animation-Delay:.2s}circle{animation/**/:p 1s}@-webkit-keyframes q{to{opacity:0}}</style><g><animate attributeName="opacity" values="1;0" dur="1s"/><animateTransform attributeName="transform" type="rotate" to="9"/><animateMotion path="M0 0h1"/><set attributeName="fill" to="red"/></g>"#,
        );
        let c = clean(s.as_bytes()).unwrap();
        for gone in ["<animate", "<set", "keyframes", "nimation", "@-webkit"] {
            assert!(
                !c.still.contains(gone),
                "reason: still_moves {gone} {}",
                c.still
            );
        }
        assert!(
            c.still.contains("rect{fill:#fff;") && c.still.contains(RECT),
            "reason: still_lost {}",
            c.still
        );
        for kept in [
            "<animate ",
            "<animateTransform",
            "<animateMotion",
            "<set",
            "@keyframes",
            "animation:p",
        ] {
            assert!(c.moving.contains(kept), "reason: moving_lost {kept}");
        }
    }

    /// The copy is aibd's writing: escaped again, its own xmlns, no comment.
    #[test]
    fn the_copy_is_written_again() {
        let s = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><!-- hi -->{HEAD}<title>a &lt;b&gt; &amp; &#x41;</title><text x="1">&quot;q&quot;</text></svg>"#
        );
        let m = moving(&s);
        assert_eq!(
            m,
            concat!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 16 16">"#,
                r#"<title>a &lt;b&gt; &amp; A</title><text x="1">"q"</text></svg>"#
            )
        );
    }

    /// aeb5c 12-16 (DESIGN-r40-ai-slots §9): every icon of the testbed's corpus cleaned once,
    /// written as `{name: {ok, out, still, dropped} | {ok:false, why}}` for apps/web/test/testbed/svg-check.cjs.
    /// Run by hand: AIB_SVG_CORPUS=<svg-icons.json> AIB_SVG_OUT=<out.json> cargo test -p aibd --lib
    /// svg_clean::tests::the_testbed_corpus -- --ignored
    #[test]
    #[ignore = "needs the testbed corpus (AIB_SVG_CORPUS) and AIB_SVG_OUT"]
    fn the_testbed_corpus() {
        let corpus: serde_json::Value = serde_json::from_slice(
            &std::fs::read(std::env::var("AIB_SVG_CORPUS").unwrap()).unwrap(),
        )
        .unwrap();
        let mut out = serde_json::Map::new();
        for kind in ["bad", "good"] {
            for one in corpus[kind].as_array().unwrap() {
                let name = one["name"].as_str().unwrap().to_string();
                let r = match clean(one["svg"].as_str().unwrap().as_bytes()) {
                    Ok(c) => {
                        serde_json::json!({"ok": true, "out": c.moving, "still": c.still, "dropped": c.dropped})
                    }
                    Err(Refused(why)) => serde_json::json!({"ok": false, "why": why}),
                };
                out.insert(name, r);
            }
        }
        std::fs::write(
            std::env::var("AIB_SVG_OUT").unwrap(),
            serde_json::to_vec_pretty(&out).unwrap(),
        )
        .unwrap();
    }
}
