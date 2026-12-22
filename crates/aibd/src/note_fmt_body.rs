//! The words a seat gives for a note, made safe to stand in a Markdown file.
//!
//! [`clean_text`] is the same rule as `brain_note::clean_text`. [`calm`] is for a note whose text
//! is written as Markdown and not inside one fence: bold, lists, tables, plain code and links to
//! the web stay as they are; what an editor would run, load, hide or take for aib's own words is
//! written so that it is shown as plain characters. It is applied line by line and applying it
//! twice changes nothing more.

use aib_approve::text::is_bad_char;

/// The longest text one note takes, in bytes.
pub const TEXT_MAX: usize = 16 * 1024;

/// The heading of the part aib writes at the end of a note.
pub const RELATED: &str = "## related";

/// The languages a code block keeps its name for. Any other name is left out, because a plugin
/// may run a block by its name.
const LANGS: [&str; 30] = [
    "bash",
    "c",
    "cpp",
    "csharp",
    "css",
    "csv",
    "diff",
    "go",
    "html",
    "ini",
    "java",
    "javascript",
    "js",
    "json",
    "jsonl",
    "kotlin",
    "log",
    "markdown",
    "md",
    "php",
    "powershell",
    "python",
    "ruby",
    "rust",
    "sh",
    "sql",
    "swift",
    "toml",
    "ts",
    "yaml",
];

/// The note's text: no NUL, control and invisible characters out except line breaks and tabs
/// (`\r\n` and `\r` become `\n`), not empty after trimming, at most [`TEXT_MAX`] bytes. Too long
/// is refused, never cut.
pub fn clean_text(t: &str) -> Result<String, &'static str> {
    if t.contains('\0') {
        return Err("note_text_bad");
    }
    let t = t.replace("\r\n", "\n").replace('\r', "\n");
    let t: String = t
        .chars()
        .filter(|c| matches!(c, '\n' | '\t') || !is_bad_char(*c))
        .collect();
    if t.trim().is_empty() {
        return Err("note_text_empty");
    }
    if t.len() > TEXT_MAX {
        return Err("note_too_large");
    }
    Ok(t)
}

/// `text` as Markdown that only shows. `title_of` answers the title of a note this seat may link
/// to, or nothing: a `[[…]]` to any other place is shown as plain characters. The number is how
/// many of those there were.
pub fn calm(text: &str, title_of: &dyn Fn(&str) -> Option<String>) -> (String, usize) {
    let mut out: Vec<String> = Vec::new();
    let mut left_out = 0;
    let mut fence: Option<(char, usize)> = None;
    // a run of backticks opened on an earlier line of this paragraph may close on this one, so
    // what looks like code here may not be: until the next blank line nothing is taken for code
    let mut open_run = false;
    for line in text.split('\n') {
        if let Some((mark, len)) = fence {
            if closes(line, mark, len) {
                out.push(line.trim().to_string());
                fence = None;
                open_run = false;
            } else {
                out.push(calm_code(line));
            }
            continue;
        }
        if let Some((mark, len, lang)) = opens(line) {
            out.push(format!("{}{lang}", mark.to_string().repeat(len)));
            fence = Some((mark, len));
            continue;
        }
        if line.trim().is_empty() {
            open_run = false;
            out.push(String::new());
            continue;
        }
        let (paired, runs_a_query) = backticks(line);
        // a table cell ends at `|` even between backticks
        let code_ok = !open_run && paired && !runs_a_query && !line.contains('|');
        if !paired || (!code_ok && any_query(line)) {
            open_run = true;
        }
        let (mut l, n) = calm_line(line, code_ok, title_of);
        left_out += n;
        if is_related_heading(&l) {
            l = format!("\\{}", l.trim_start());
        }
        out.push(l);
    }
    if let Some((mark, len)) = fence {
        // an unclosed block would take in what aib writes after it
        out.push(mark.to_string().repeat(len));
    }
    (
        out.join("\n").trim_matches('\n').trim_end().to_string(),
        left_out,
    )
}

/// One line of words that stands in a line of aib's own (the reason of a link).
pub fn calm_words(line: &str) -> String {
    calm_line(line, false, &|_| None).0
}

/// A line inside a code block: shown as it is, but for the mark a template plugin runs wherever
/// it stands, and aib's own heading.
pub fn calm_code(line: &str) -> String {
    let l = line.replace("<%", "< %");
    if l.trim_end() == RELATED {
        format!(" {l}")
    } else {
        l
    }
}

/// A code block that opens at the very start of a line: its mark, its length, the language kept.
/// No other place has one: [`calm_line`] writes marks that could open a block after spaces, in a
/// list or in a quote as plain characters, so nobody has to work out what stands in what.
fn opens(line: &str) -> Option<(char, usize, String)> {
    let mark = line.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let len = line.chars().take_while(|c| *c == mark).count();
    let info = &line[len..];
    if len < 3 || (mark == '`' && info.contains('`')) {
        return None;
    }
    let lang = info.split_whitespace().next().unwrap_or("").to_lowercase();
    let lang = if LANGS.contains(&lang.as_str()) {
        lang
    } else {
        String::new()
    };
    Some((mark, len, lang))
}

/// Whether `line` closes a block opened with `len` of `mark`.
pub fn closes(line: &str, mark: char, len: usize) -> bool {
    let indent = line.len() - line.trim_start_matches(' ').len();
    let l = line.trim();
    indent < 4 && !l.is_empty() && l.chars().all(|c| c == mark) && l.len() >= len
}

fn is_related_heading(line: &str) -> bool {
    let l = line.trim();
    let words = l.trim_start_matches('#');
    words.len() < l.len()
        && words
            .trim()
            .trim_end_matches('#')
            .trim()
            .eq_ignore_ascii_case("related")
}

/// The run of backticks that starts at `at`.
fn run_at(c: &[char], at: usize) -> usize {
    c[at..].iter().take_while(|x| **x == '`').count()
}

/// Where the run that closes a code span of `n` backticks starts, looking from `from`.
fn span_end(c: &[char], from: usize, n: usize) -> Option<usize> {
    let mut i = from;
    while i < c.len() {
        if c[i] == '`' {
            let r = run_at(c, i);
            if r == n {
                return Some(i);
            }
            i += r;
        } else {
            i += 1;
        }
    }
    None
}

/// Whether what follows a run of backticks starts an inline query.
fn is_query(rest: &[char]) -> bool {
    let mut r = rest.iter().skip_while(|c| c.is_whitespace());
    match r.next() {
        Some('=') => true,
        Some('$') => r.next() == Some(&'='),
        _ => false,
    }
}

/// Whether any run of backticks in the line, opening or closing, has a query after it.
fn any_query(line: &str) -> bool {
    let c: Vec<char> = line.chars().collect();
    (0..c.len()).any(|i| c[i] == '`' && is_query(&c[i + run_at(&c, i)..]))
}

/// Whether every run of backticks in the line closes on it, and whether an opening one starts a
/// query.
fn backticks(line: &str) -> (bool, bool) {
    let c: Vec<char> = line.chars().collect();
    let (mut paired, mut query) = (true, false);
    let mut i = 0;
    while i < c.len() {
        match c[i] {
            '\\' => i += 2,
            '`' => {
                let n = run_at(&c, i);
                query |= is_query(&c[i + n..]);
                match span_end(&c, i + n, n) {
                    Some(e) => i = e + n,
                    None => {
                        paired = false;
                        i += n;
                    }
                }
            }
            _ => i += 1,
        }
    }
    (paired, query)
}

fn is_web(rest: &[char]) -> bool {
    let s: String = rest
        .iter()
        .skip_while(|c| **c == ' ')
        .take(8)
        .collect::<String>()
        .to_ascii_lowercase();
    s.starts_with("https://") || s.starts_with("http://")
}

/// `#word` as an editor reads a tag: at least one character that is not a digit.
fn is_tag(rest: &[char]) -> bool {
    rest.iter()
        .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/'))
        .any(|c| !c.is_ascii_digit())
}

fn calm_line(
    line: &str,
    code_ok: bool,
    title_of: &dyn Fn(&str) -> Option<String>,
) -> (String, usize) {
    let c: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len() + 16);
    let mut left_out = 0;
    let mut i = 0;
    while i < c.len() {
        let next = c.get(i + 1).copied();
        match c[i] {
            '\\' if next.is_some_and(|n| n.is_ascii_punctuation()) => {
                out.push('\\');
                out.extend(next);
                i += 2;
            }
            '`' => {
                let n = run_at(&c, i);
                let end = if code_ok {
                    span_end(&c, i + n, n)
                } else {
                    None
                };
                if let Some(e) = end {
                    out.extend(&c[i..e + n]);
                    i = e + n;
                } else {
                    // three or more could open a block
                    let plain = n >= 3 || is_query(&c[i + n..]);
                    let mark = if plain { "\\`" } else { "`" };
                    out.push_str(&mark.repeat(n));
                    i += n;
                }
            }
            '~' => {
                let n = c[i..].iter().take_while(|x| **x == '~').count();
                out.push_str(&if n >= 3 { "\\~" } else { "~" }.repeat(n));
                i += n;
            }
            '<' => {
                let plain = next.is_none_or(|n| {
                    n.is_whitespace() || n.is_ascii_digit() || matches!(n, '=' | '-' | '%' | '\\')
                });
                out.push_str(if plain { "<" } else { "\\<" });
                i += 1;
            }
            '[' => {
                if out.ends_with('!') {
                    out.push(' '); // no picture and no embedded note
                }
                if next == Some('[') {
                    if let Some((shown, len)) = known_link(&c[i..], title_of) {
                        out.push_str(&shown);
                        i += len;
                    } else {
                        left_out += 1;
                        out.push_str("\\[\\[");
                        i += 2;
                    }
                } else {
                    let plain = next != Some('!') && !out.ends_with('[');
                    out.push_str(if plain { "[" } else { "\\[" });
                    i += 1;
                }
            }
            m @ ('(' | ':') if out.ends_with(']') && !is_web(&c[i + 1..]) => {
                out.push('\\');
                out.push(m);
                i += 1;
            }
            ':' if next == Some('/') && c.get(i + 2) == Some(&'/') => {
                let scheme: String = out
                    .chars()
                    .rev()
                    .take_while(|x| x.is_ascii_alphanumeric() || matches!(x, '+' | '.' | '-'))
                    .collect();
                // read backwards
                let web =
                    scheme.eq_ignore_ascii_case("ptth") || scheme.eq_ignore_ascii_case("sptth");
                out.push_str(if web { ":/" } else { ":\\/" });
                i += 2;
            }
            m @ ('%' | '$') if next == Some(m) || out.ends_with(m) => {
                out.push('\\');
                out.push(m);
                i += 1;
            }
            '#' if is_tag(&c[i + 1..])
                && !out.ends_with(|p: char| {
                    p.is_alphanumeric() || matches!(p, '/' | '&' | '=' | '?' | '-' | '_')
                }) =>
            {
                out.push_str("\\#");
                i += 1;
            }
            x => {
                out.push(x);
                i += 1;
            }
        }
    }
    (out.replace("<%", "< %"), left_out)
}

/// A `[[uid]]` or `[[uid|words]]` at the start of `c` whose note this seat may link to: written
/// with the title aib knows, never with the words given.
fn known_link(c: &[char], title_of: &dyn Fn(&str) -> Option<String>) -> Option<(String, usize)> {
    let inner: String = c[2..]
        .iter()
        .take_while(|x| !matches!(x, '[' | ']'))
        .collect();
    let len = inner.chars().count();
    if c.get(2 + len) != Some(&']') || c.get(3 + len) != Some(&']') {
        return None;
    }
    let uid = inner.split('|').next().unwrap_or("").trim();
    if !crate::note_fmt::uid_ok(uid) {
        return None;
    }
    let title = title_of(uid)?;
    Some((crate::note_fmt::wikilink(uid, &title), len + 4))
}
