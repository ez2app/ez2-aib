//! The words a finger window shows, with nothing in them that reads like a sha (c2f0b
//! REVIEW-frontdoor1 L1 and after; see [`no_sha`]). Moved here unchanged from `consent_run` in r44
//! (001c4 12-17, R16): `consent_run` is macOS only, and `brain_lib::showable` uses the same rule
//! on every platform, so Windows did not build. No platform code here.

/// Characters the sheet's own words keep (c2f0b r6 L1): ASCII you can see, the space, CJK
/// letters and punctuation, general punctuation and arrows; anything else becomes `?`, so no
/// look-alike letter (Cyrillic, Greek, mathematical bold…) can pass for a hex digit.
fn kept(c: char) -> bool {
    c == ' '
        || c.is_ascii_graphic()
        || matches!(c as u32,
            0x2010..=0x2027 | 0x2190..=0x21FF | 0x3000..=0x303F | 0x3040..=0x30FF
            | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xAC00..=0xD7AF
            | 0xFF00..=0xFFEF)
}

/// The sheet's own words with nothing in them that reads like a sha (c2f0b REVIEW-frontdoor1 L1;
/// f163c / 3e53b / c2f0b r6–r8 L1; ebab8 15:56: this is the last change to it). Full-width
/// letters and digits are read as ASCII, then every character not [`kept`] becomes `?`. A run
/// of hex digits with any characters that are neither letters nor digits between them is one
/// run; it becomes `…` when it holds eight or more digits in one piece, or twelve or more in
/// pieces (a seat code and a date, `c2f0b-1203`, stay; any 16-digit sha does not). An IPv4
/// address (four pieces of one to three digits, dots between) stays. The words sha256 and
/// 前 16 become `…` too. What it cannot promise: the window's first line, computed by aibd, is
/// the only sha that counts; the words under 「單子自己寫的:」 are the sheet's and not to be
/// trusted.
pub fn no_sha(s: &str) -> String {
    let c: Vec<char> = s
        .chars()
        .map(|c| match c {
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            '\u{3000}' => ' ',
            c => c,
        })
        .map(|c| if kept(c) { c } else { '?' })
        .collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < c.len() {
        if !c[i].is_ascii_hexdigit() {
            out.push(c[i]);
            i += 1;
            continue;
        }
        // one run: pieces of hex digits, anything neither a letter nor a digit between them
        let start = i;
        let (mut pieces, mut letter, mut dots_only) = (Vec::new(), false, true);
        loop {
            let from = i;
            while i < c.len() && c[i].is_ascii_hexdigit() {
                letter |= c[i].is_ascii_alphabetic();
                i += 1;
            }
            pieces.push(i - from);
            let gap = c[i..].iter().take_while(|g| !g.is_alphanumeric()).count();
            if gap > 0 && c.get(i + gap).is_some_and(char::is_ascii_hexdigit) {
                dots_only &= gap == 1 && c[i] == '.';
                i += gap;
                continue;
            }
            break;
        }
        let digits: usize = pieces.iter().sum();
        let ipv4 =
            !letter && dots_only && pieces.len() == 4 && pieces.iter().all(|n| (1..=3).contains(n));
        let enough = if pieces.len() > 1 { 12 } else { 8 };
        if digits >= enough && !ipv4 {
            out.push('…');
        } else {
            out.extend(&c[start..i]);
        }
    }
    for word in ["sha256", "sha-256", "sha_256", "sha 256", "前 16", "前16"] {
        while let Some(at) = out.to_ascii_lowercase().find(word) {
            out.replace_range(at..at + word.len(), "…");
        }
    }
    out
}
