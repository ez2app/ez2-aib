//! System-wide keys (DESIGN-rail-R2b-hotkeys r2): aibd runs itself again as
//! `aibd hotkey-run <rail> <ask> <shot>`, each a key like `C-A-r` or `-` for none. That process
//! asks the system for those keys and for nothing else, and says on stdout which were pressed.
//! It never sees any other key: no hook, no raw input, no permission.
//!
//! What it prints, one per line, and nothing else:
//! - `v <version>` first, so an aibd updated on disk but not yet started anew can tell;
//! - `on <slot>` or `no <slot>` for each key asked for (`no`: the system did not give it);
//! - `<slot>` when pressed, at most one each [`GAP`], never while the screen is locked.
//!
//! It ends when stdin does, so an aibd that dies leaves no key held.

use std::ffi::OsString;
use std::time::Duration;

/// The whole first argument.
pub const RUN_ARG: &str = "hotkey-run";
/// What a press may do, in slot order (1..=3). A press only ever shows something: none of these
/// sends, allows, approves or closes anything.
pub const ACTIONS: [&str; 3] = ["rail", "ask", "shot"];
/// The least time between two presses told.
pub const GAP: Duration = Duration::from_millis(500);
/// Exit: the arguments are not exactly a version this understands.
pub const BAD_ARGS: u8 = 64;
/// Whether this platform has them.
pub const HERE: bool = cfg!(windows);
/// Exit: no system-wide keys on this platform (yet).
pub const NOT_HERE: u8 = 3;

/// One key with what is held: `C-` Ctrl / ⌃, `A-` Alt / ⌥, `S-` Shift, `M-` ⌘, in that order, then
/// a small letter, a digit or `F1`..`F12`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Combo {
    pub alt: bool,
    pub shift: bool,
    pub meta: bool,
    pub key: Key,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// `a`..=`z` or `0`..=`9`.
    Char(u8),
    /// 1..=12.
    F(u8),
}

/// Keys the system or the browsers use that would pass the shape (a key given to us stops
/// working in every other program).
const TAKEN_MAC: &[&str] = &[
    "C-M-q", "C-M-f", "C-M-d", "C-S-M-3", "C-S-M-4", "C-S-M-5", "C-S-M-6",
];
const TAKEN_OTHER: &[&str] = &[
    "C-S-a", "C-S-b", "C-S-c", "C-S-d", "C-S-g", "C-S-i", "C-S-j", "C-S-k", "C-S-m", "C-S-n",
    "C-S-o", "C-S-p", "C-S-q", "C-S-r", "C-S-s", "C-S-t", "C-S-u", "C-S-v", "C-S-w", "C-S-x",
    "C-S-y", "C-S-z", "C-A-F1", "C-A-F2", "C-A-F3", "C-A-F4", "C-A-F5", "C-A-F6", "C-A-F7",
];

/// `None` unless the text is exactly one allowed key: Ctrl and at least one more held, a letter,
/// digit or F key, not among the taken ones, and no Windows key on Windows.
pub fn parse(text: &str) -> Option<Combo> {
    parse_for(text, cfg!(target_os = "macos"))
}

fn parse_for(text: &str, mac: bool) -> Option<Combo> {
    let taken = if mac { TAKEN_MAC } else { TAKEN_OTHER };
    shape(text).filter(|c| (mac || !c.meta) && !taken.contains(&text))
}

fn shape(text: &str) -> Option<Combo> {
    let mut rest = text.strip_prefix("C-")?;
    let mut held = |p: &str| {
        let cut = rest.strip_prefix(p);
        rest = cut.unwrap_or(rest);
        cut.is_some()
    };
    let (alt, shift, meta) = (held("A-"), held("S-"), held("M-"));
    let key = match rest.as_bytes() {
        [c @ (b'a'..=b'z' | b'0'..=b'9')] => Key::Char(*c),
        // one spelling only: "F01" and "F+1" are no key
        _ => Key::F((1..=12).find(|n| rest == format!("F{n}"))?),
    };
    (alt || shift || meta).then_some(Combo {
        alt,
        shift,
        meta,
        key,
    })
}

/// The three slots from the arguments after [`RUN_ARG`]: exactly three, each an allowed key or
/// `-`, at least one key, no key twice.
pub fn slots(args: &[OsString]) -> Option<[Option<Combo>; 3]> {
    let [a, b, c] = args else { return None };
    let one = |x: &OsString| match x.to_str()? {
        "-" => Some(None),
        t => parse(t).map(Some),
    };
    let s = [one(a)?, one(b)?, one(c)?];
    let twice = |i: usize, j: usize| s[i].is_some() && s[i] == s[j];
    (s.iter().any(Option::is_some) && !twice(0, 1) && !twice(0, 2) && !twice(1, 2)).then_some(s)
}

/// Are these the arguments of the second aibd (looked at before anything else in `main`)?
pub fn asked(args: &[OsString]) -> bool {
    args.first().is_some_and(|a| a == RUN_ARG)
}

/// The second aibd's whole life: reads no setting and no file, writes none.
pub fn run(args: &[OsString], version: &str) -> u8 {
    let Some(s) = args.split_first().and_then(|(_, rest)| slots(rest)) else {
        return BAD_ARGS;
    };
    if !say(&format!("v {version}")) {
        return 0;
    }
    // the end of aibd is the end of stdin; the system takes the keys back with the process
    std::thread::spawn(|| {
        let mut buf = [0u8; 64];
        let mut i = std::io::stdin().lock();
        while matches!(std::io::Read::read(&mut i, &mut buf), Ok(n) if n > 0) {}
        std::process::exit(0);
    });
    imp::hold(&s)
}

/// One line out, at once; `false` when nobody reads any more.
fn say(line: &str) -> bool {
    use std::io::Write;
    let mut o = std::io::stdout().lock();
    writeln!(o, "{line}").and_then(|()| o.flush()).is_ok()
}

/// Lets a press through when the last one told is [`GAP`] ago.
#[derive(Debug, Default)]
pub struct Pace(Option<std::time::Instant>);

impl Pace {
    pub fn lets(&mut self, now: std::time::Instant) -> bool {
        let ok = self
            .0
            .is_none_or(|t| now.saturating_duration_since(t) >= GAP);
        if ok {
            self.0 = Some(now);
        }
        ok
    }
}

#[cfg(windows)]
mod imp {
    use super::{say, Combo, Key, Pace};
    use windows_sys::Win32::System::StationsAndDesktops::{
        CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, DESKTOP_READOBJECTS, UOI_NAME,
    };
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        RegisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VK_F1,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

    fn codes(c: &Combo) -> (HOT_KEY_MODIFIERS, u32) {
        let mut m = MOD_CONTROL | MOD_NOREPEAT;
        if c.alt {
            m |= MOD_ALT;
        }
        if c.shift {
            m |= MOD_SHIFT;
        }
        let vk = match c.key {
            // a letter's or digit's virtual key is its capital in ASCII
            Key::Char(b) => u32::from(b.to_ascii_uppercase()),
            Key::F(n) => u32::from(VK_F1) + u32::from(n) - 1,
        };
        (m, vk)
    }

    /// Is the person's own desktop the one shown (not the lock or sign-in screen)?
    fn own_desktop() -> bool {
        // SAFETY: plain values; the handle is checked and closed below.
        let d = unsafe { OpenInputDesktop(0, 0, DESKTOP_READOBJECTS) };
        if d.is_null() {
            return false;
        }
        let mut name = [0u16; 64];
        let mut need = 0u32;
        // SAFETY: `name` is that many bytes long and `need` is ours; `d` is open.
        let ok = unsafe {
            GetUserObjectInformationW(
                d,
                UOI_NAME,
                name.as_mut_ptr().cast(),
                size_of_val(&name) as u32,
                &mut need,
            )
        } != 0;
        // SAFETY: `d` was opened above and is not used after.
        unsafe { CloseDesktop(d) };
        let want: Vec<u16> = "Default".encode_utf16().chain([0]).collect();
        ok && name.starts_with(&want)
    }

    pub fn hold(s: &[Option<Combo>; 3]) -> u8 {
        for (i, c) in s.iter().enumerate() {
            let Some(c) = c else { continue };
            let (m, vk) = codes(c);
            // SAFETY: no window: the message comes to this thread's queue; the id is 1..=3.
            let ok = unsafe { RegisterHotKey(std::ptr::null_mut(), i as i32 + 1, m, vk) } != 0;
            if !say(&format!("{} {}", if ok { "on" } else { "no" }, i + 1)) {
                return 0;
            }
        }
        let mut pace = Pace::default();
        let mut msg = MSG::default();
        // SAFETY: `msg` is ours; no window filter. 0 = quit, -1 = error: both end the loop.
        while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
            if msg.message == WM_HOTKEY
                && (1..=3).contains(&msg.wParam)
                && own_desktop()
                && pace.lets(std::time::Instant::now())
                && !say(&msg.wParam.to_string())
            {
                break;
            }
        }
        0
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn a_key_becomes_the_systems_codes() {
            let of = |t: &str| super::super::parse(t).map(|c| super::codes(&c));
            assert_eq!(of("C-A-r"), Some((0x4003, 0x52)), "reason: hotkey_codes");
            assert_eq!(
                of("C-A-S-F12"),
                Some((0x4007, 0x7B)),
                "reason: hotkey_codes"
            );
        }
    }
}

/// macOS waits for the trial on a real machine (does a process with no window get the keys);
/// Linux has none.
#[cfg(not(windows))]
mod imp {
    pub fn hold(_: &[Option<super::Combo>; 3]) -> u8 {
        super::NOT_HERE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_three_things_that_show_are_there() {
        assert_eq!(ACTIONS, ["rail", "ask", "shot"], "reason: hotkey_actions");
    }

    #[test]
    fn a_key_needs_ctrl_and_one_more_and_one_spelling() {
        for (t, mac) in [
            ("C-A-r", true),
            ("C-A-r", false),
            ("C-S-a", true),
            ("C-A-S-M-9", true),
            ("C-A-S-F12", false),
        ] {
            assert!(parse_for(t, mac).is_some(), "reason: hotkey_refused {t}");
        }
        for t in [
            "", "-", "r", "C-r", "A-S-r", "S-r", "M-r", "C-A-R", "C-A-", "C-A-rr", "C-S-A-r",
            "C-A-F0", "C-A-F13", "C-A-F01", "C-A-F+1", "C-A-é", "C-A-r ", "C-A-Tab", "C-C-r",
        ] {
            for mac in [true, false] {
                assert_eq!(parse_for(t, mac), None, "reason: hotkey_shape {t:?}");
            }
        }
        assert_eq!(parse_for("C-M-r", false), None, "reason: hotkey_win_key");
    }

    #[test]
    fn keys_the_system_and_browsers_use_are_refused() {
        for (t, mac) in [
            ("C-M-q", true),
            ("C-M-f", true),
            ("C-S-t", false),
            ("C-S-n", false),
        ] {
            assert_eq!(
                parse_for(t, mac),
                None,
                "reason: hotkey_taken_by_system {t}"
            );
        }
        // each listed one has the allowed shape, or listing it says nothing
        for t in TAKEN_MAC.iter().chain(TAKEN_OTHER) {
            assert!(shape(t).is_some(), "reason: hotkey_list_shape {t}");
        }
    }

    #[test]
    fn the_arguments_are_exactly_three_slots_with_no_key_twice() {
        let s = |v: &[&str]| slots(&v.iter().map(OsString::from).collect::<Vec<_>>());
        assert!(s(&["C-A-r", "-", "C-A-s"]).is_some_and(|x| x[1].is_none() && x[2].is_some()));
        for bad in [
            &["-", "-", "-"][..],
            &["C-A-r", "-"],
            &["C-A-r", "-", "-", "-"],
            &["C-A-r", "C-A-r", "-"],
            &["C-A-r", "-", "C-A-r"],
            &["-", "C-A-r", "C-A-r"],
            &["C-A-r", "-", "--help"],
        ] {
            assert_eq!(s(bad), None, "reason: hotkey_args {bad:?}");
        }
    }

    #[test]
    fn presses_are_told_at_most_twice_a_second() {
        let t = std::time::Instant::now();
        let mut p = Pace::default();
        assert!(p.lets(t));
        assert!(
            !p.lets(t + GAP - Duration::from_millis(1)),
            "reason: hotkey_pace"
        );
        assert!(p.lets(t + GAP));
    }
}
