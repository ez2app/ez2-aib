//! T1 (IFACE-confirm-typed-6770f-1128 r0; 3e53b PRE-READ-confirm-typed-3e53b-1128 0/0/2/3): a
//! window of the system's own, on top, that shows a text (a red-level delete's risks) and asks
//! the owner to type a fixed phrase. It answers only whether the phrase was typed, never the
//! text typed.
//!
//! This is not a defence: a same-account program can send keys (3e53b 15:42; DECISION-cleanup
//! -catalog r2). The fingerprint that follows is. Typing only makes a person stop and read.
//!
//! - **macOS**: `CFUserNotificationCreate` with one text field (CoreFoundation, callable from
//!   any thread, its own time limit). The text is read only when the answer is exactly the
//!   default button (a time-out is a cancel: L2). Pasting cannot be stopped there; the window
//!   says to type it.
//! - **Windows**: a window of ours (`CreateWindowExW`, topmost): the text, an edit box, OK and
//!   Cancel; the edit box is subclassed so paste (`WM_PASTE`, Ctrl+V, Shift+Insert, the context
//!   menu) does nothing; a `SetTimer` of the window ends it at the time limit. Not in an
//!   interactive session (session 0) ⇒ unavailable. The subclass not set ⇒ unavailable (3e53b).
//! - Anywhere else: unavailable.
//!
//! Every answer but [`Answer::Typed`] is a no for the caller. (`CFUserNotification.h`,
//! `winuser.h`: public.)

use std::time::Duration;

/// What the window shows and asks for.
#[derive(Clone, Debug)]
pub struct Ask<'a> {
    /// The window's title line.
    pub title: &'a str,
    /// The text above the field (the risks), shown as given.
    pub body: &'a str,
    /// The phrase to type, from the caller's constants.
    pub phrase: &'a str,
    /// How long the window stays (at most [`TIMEOUT_MAX`]).
    pub timeout: Duration,
}

/// The longest a window stays.
pub const TIMEOUT_MAX: Duration = Duration::from_secs(120);

/// How the window ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The phrase was typed exactly and OK pressed.
    Typed,
    /// OK pressed with anything else typed.
    Mistyped,
    Cancelled,
    TimedOut,
    /// No window could be shown here (`no_gui`, `no_window`, `no_subclass`, `no_timer`,
    /// `unsupported`).
    Unavailable(&'static str),
}

/// The typed text is the phrase: the same characters, nothing around them (no trimming, no
/// folding: a full-width space, a zero-width one, simplified characters or a line break are
/// all another text).
pub fn phrase_ok(typed: &str, phrase: &str) -> bool {
    !phrase.is_empty() && typed == phrase
}

/// Shows the window and waits for it (blocking: call it off an async runtime's threads).
pub fn confirm_typed(ask: &Ask) -> Answer {
    let ask = Ask {
        timeout: ask.timeout.min(TIMEOUT_MAX),
        ..ask.clone()
    };
    if ask.phrase.is_empty() || ask.timeout.is_zero() {
        return Answer::Unavailable("unsupported");
    }
    imp::confirm(&ask)
}

#[cfg(target_os = "macos")]
mod imp {
    use super::{phrase_ok, Answer, Ask};
    use std::ffi::{c_char, c_void};

    type CFTypeRef = *const c_void;
    type CFStringRef = *const c_void;

    /// `kCFStringEncodingUTF8`.
    const UTF8: u32 = 0x0800_0100;
    /// `kCFUserNotificationNoteAlertLevel`.
    const NOTE_ALERT: usize = 1;
    /// The low two bits of the response: `kCFUserNotificationDefaultResponse` is 0.
    const BUTTON_MASK: usize = 3;
    const DEFAULT_RESPONSE: usize = 0;

    /// Opaque CoreFoundation callback tables; only their address is used (the same type as
    /// `presence_macos` / `thermal_macos` declare: one signature for each symbol in the crate).
    #[repr(C)]
    struct CallBacks {
        _p: [u8; 0],
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        static kCFTypeDictionaryKeyCallBacks: CallBacks;
        static kCFTypeDictionaryValueCallBacks: CallBacks;
        static kCFTypeArrayCallBacks: CallBacks;
        static kCFUserNotificationAlertHeaderKey: CFStringRef;
        static kCFUserNotificationAlertMessageKey: CFStringRef;
        static kCFUserNotificationDefaultButtonTitleKey: CFStringRef;
        static kCFUserNotificationAlternateButtonTitleKey: CFStringRef;
        static kCFUserNotificationTextFieldTitlesKey: CFStringRef;
        static kCFUserNotificationTextFieldValuesKey: CFStringRef;
        fn CFRelease(cf: CFTypeRef);
        fn CFStringCreateWithBytes(
            alloc: CFTypeRef,
            bytes: *const u8,
            len: isize,
            enc: u32,
            external: u8,
        ) -> CFStringRef;
        fn CFStringGetLength(s: CFStringRef) -> isize;
        fn CFStringGetCString(s: CFStringRef, buf: *mut c_char, size: isize, enc: u32) -> u8;
        fn CFArrayCreate(
            alloc: CFTypeRef,
            values: *const CFTypeRef,
            n: isize,
            callbacks: *const CallBacks,
        ) -> CFTypeRef;
        fn CFDictionaryCreate(
            alloc: CFTypeRef,
            keys: *const CFTypeRef,
            values: *const CFTypeRef,
            n: isize,
            key_callbacks: *const CallBacks,
            value_callbacks: *const CallBacks,
        ) -> CFTypeRef;
        fn CFUserNotificationCreate(
            alloc: CFTypeRef,
            timeout: f64,
            flags: usize,
            error: *mut i32,
            dictionary: CFTypeRef,
        ) -> CFTypeRef;
        fn CFUserNotificationReceiveResponse(
            n: CFTypeRef,
            timeout: f64,
            response: *mut usize,
        ) -> i32;
        fn CFUserNotificationGetResponseValue(
            n: CFTypeRef,
            key: CFStringRef,
            idx: isize,
        ) -> CFStringRef;
    }

    /// A CoreFoundation object we own (from a Create call), released once on drop.
    struct Owned(CFTypeRef);
    impl Drop for Owned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` came from a CoreFoundation Create call (one reference, ours)
                // and is released only here, once.
                unsafe { CFRelease(self.0) };
            }
        }
    }

    fn cf_string(s: &str) -> Owned {
        let Ok(len) = isize::try_from(s.len()) else {
            return Owned(std::ptr::null());
        };
        // SAFETY: `s` is `len` bytes of UTF-8 that live for the call; no allocator (default),
        // not external (CoreFoundation copies the bytes).
        Owned(unsafe { CFStringCreateWithBytes(std::ptr::null(), s.as_ptr(), len, UTF8, 0) })
    }

    /// The text of a CFString we do not own (a response value), or none.
    fn read_string(s: CFStringRef) -> Option<String> {
        if s.is_null() {
            return None;
        }
        // SAFETY: `s` is a live CFString (the notification that holds it is alive).
        let units = unsafe { CFStringGetLength(s) };
        let cap = usize::try_from(units)
            .ok()?
            .checked_mul(4)?
            .checked_add(1)?;
        let mut buf = vec![0u8; cap];
        let size = isize::try_from(cap).ok()?;
        // SAFETY: `buf` is `size` writable bytes for the call; UTF-8 needs at most four bytes a
        // UTF-16 unit, plus the NUL.
        let ok = unsafe { CFStringGetCString(s, buf.as_mut_ptr().cast(), size, UTF8) };
        if ok == 0 {
            return None;
        }
        let end = buf.iter().position(|b| *b == 0)?;
        buf.truncate(end);
        String::from_utf8(buf).ok()
    }

    pub(super) fn confirm(ask: &Ask) -> Answer {
        // the framework's constant callback tables: only their address (no read)
        let keys_cb = &raw const kCFTypeDictionaryKeyCallBacks;
        let values_cb = &raw const kCFTypeDictionaryValueCallBacks;
        let array_cb = &raw const kCFTypeArrayCallBacks;
        // SAFETY: reading a constant CFString key of CoreFoundation's (set before any call).
        let header_key = unsafe { kCFUserNotificationAlertHeaderKey };
        // SAFETY: as above.
        let message_key = unsafe { kCFUserNotificationAlertMessageKey };
        // SAFETY: as above.
        let ok_key = unsafe { kCFUserNotificationDefaultButtonTitleKey };
        // SAFETY: as above.
        let cancel_key = unsafe { kCFUserNotificationAlternateButtonTitleKey };
        // SAFETY: as above.
        let fields_key = unsafe { kCFUserNotificationTextFieldTitlesKey };
        // SAFETY: as above.
        let values_key = unsafe { kCFUserNotificationTextFieldValuesKey };
        let title = cf_string(ask.title);
        let body = cf_string(&format!(
            "{}\n\n請自己打「{}」(不要貼上)",
            ask.body, ask.phrase
        ));
        let ok = cf_string("確定");
        let cancel = cf_string("取消");
        let field = cf_string(ask.phrase);
        if [&title, &body, &ok, &cancel, &field]
            .iter()
            .any(|o| o.0.is_null())
        {
            return Answer::Unavailable("no_window");
        }
        let one = [field.0];
        // SAFETY: `one` is one live CFString for the call; the array retains it.
        let fields = Owned(unsafe { CFArrayCreate(std::ptr::null(), one.as_ptr(), 1, array_cb) });
        if fields.0.is_null() {
            return Answer::Unavailable("no_window");
        }
        let keys = [header_key, message_key, ok_key, cancel_key, fields_key];
        let values = [title.0, body.0, ok.0, cancel.0, fields.0];
        // SAFETY: `keys` and `values` are five live CF objects each for the call; the
        // dictionary retains them (CFType callbacks).
        let dict = Owned(unsafe {
            CFDictionaryCreate(
                std::ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                5,
                keys_cb,
                values_cb,
            )
        });
        if dict.0.is_null() {
            return Answer::Unavailable("no_window");
        }
        let secs = ask.timeout.as_secs_f64();
        let mut error: i32 = 0;
        // SAFETY: `dict` is a live dictionary for the call and `error` a writable i32.
        let n = Owned(unsafe {
            CFUserNotificationCreate(std::ptr::null(), secs, NOTE_ALERT, &mut error, dict.0)
        });
        if n.0.is_null() || error != 0 {
            // no window server for this process (ssh, a background session)
            return Answer::Unavailable("no_gui");
        }
        let mut response: usize = 0;
        // SAFETY: `n` is the live notification and `response` a writable usize.
        let got = unsafe { CFUserNotificationReceiveResponse(n.0, secs, &mut response) };
        if got != 0 {
            return Answer::TimedOut;
        }
        if response & BUTTON_MASK != DEFAULT_RESPONSE {
            // the other button, closed, or the time limit (a cancel)
            return Answer::Cancelled;
        }
        // SAFETY: `n` is alive and answered; index 0 is its one text field.
        let value = unsafe { CFUserNotificationGetResponseValue(n.0, values_key, 0) };
        match read_string(value) {
            Some(t) if phrase_ok(&t, ask.phrase) => Answer::Typed,
            _ => Answer::Mistyped,
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::{phrase_ok, Answer, Ask};
    use std::cell::{Cell, RefCell};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateFontW, DeleteObject, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
        DEFAULT_PITCH, FW_NORMAL, HFONT, OUT_DEFAULT_PRECIS,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, SetFocus, VK_CONTROL, VK_INSERT, VK_SHIFT,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
        GetMessageW, GetSystemMetrics, GetWindowTextLengthW, GetWindowTextW, IsDialogMessageW,
        KillTimer, PostQuitMessage, RegisterClassW, SendMessageW, SetForegroundWindow, SetTimer,
        SetWindowLongPtrW, TranslateMessage, BS_DEFPUSHBUTTON, BS_PUSHBUTTON, ES_AUTOHSCROLL,
        ES_AUTOVSCROLL, ES_MULTILINE, ES_READONLY, GWLP_WNDPROC, HMENU, MSG, SM_CXSCREEN,
        SM_CYSCREEN, WM_CHAR, WM_CLOSE, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_KEYDOWN,
        WM_PASTE, WM_SETFONT, WM_TIMER, WNDCLASSW, WNDPROC, WS_BORDER, WS_CAPTION, WS_CHILD,
        WS_EX_CONTROLPARENT, WS_EX_DLGMODALFRAME, WS_EX_TOPMOST, WS_POPUP, WS_SYSMENU, WS_TABSTOP,
        WS_VISIBLE, WS_VSCROLL,
    };

    /// `IDOK` / `IDCANCEL`: what IsDialogMessageW sends for Enter / Esc.
    const ID_OK: usize = 1;
    const ID_CANCEL: usize = 2;
    const ID_EDIT: usize = 3;
    const ID_BODY: usize = 4;

    /// The risks' box: many lines, read only, a scroll bar (never cut off).
    pub(super) fn body_style() -> u32 {
        WS_BORDER | WS_VSCROLL | WS_TABSTOP | (ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL) as u32
    }
    const TIMER: usize = 1;
    /// Ctrl+V as a character.
    const CTRL_V: usize = 0x16;
    const KEY_V: usize = 0x56;

    thread_local! {
        static RESULT: Cell<Option<Answer>> = const { Cell::new(None) };
        static EDIT: Cell<HWND> = const { Cell::new(null_mut()) };
        static EDIT_PROC: Cell<WNDPROC> = const { Cell::new(None) };
        static PHRASE: RefCell<String> = const { RefCell::new(String::new()) };
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn down(vk: u16) -> bool {
        // SAFETY: reads this thread's keyboard state; no pointers
        let s = unsafe { GetKeyState(i32::from(vk)) };
        s < 0
    }

    /// The edit box: paste in any form does nothing (3e53b PRE-READ-confirm-typed 2).
    unsafe extern "system" fn edit_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        let paste = match msg {
            WM_PASTE | WM_CONTEXTMENU => true,
            WM_CHAR => wp == CTRL_V,
            WM_KEYDOWN => {
                (wp == KEY_V && down(VK_CONTROL))
                    || (wp == usize::from(VK_INSERT) && down(VK_SHIFT))
            }
            _ => false,
        };
        if paste {
            return 0;
        }
        let old = EDIT_PROC.with(Cell::get);
        // SAFETY: `old` is the edit control's own procedure, saved when it was replaced; the
        // message is passed on unchanged
        unsafe { CallWindowProcW(old, h, msg, wp, lp) }
    }

    fn end(h: HWND, a: Answer) {
        RESULT.with(|r| {
            if r.get().is_none() {
                r.set(Some(a));
            }
        });
        // SAFETY: `h` is our live window; destroying it posts WM_DESTROY
        unsafe { DestroyWindow(h) };
    }

    /// The edit box holds the phrase; the text is wiped from our buffer after the comparison.
    fn typed_now() -> bool {
        let e = EDIT.with(Cell::get);
        // SAFETY: `e` is the live edit control of our window
        let n = unsafe { GetWindowTextLengthW(e) };
        let Ok(len) = usize::try_from(n) else {
            return false;
        };
        let mut buf = vec![0u16; len + 1];
        let cap = i32::try_from(buf.len()).unwrap_or(0);
        // SAFETY: `buf` is `cap` writable UTF-16 units for the call
        let got = unsafe { GetWindowTextW(e, buf.as_mut_ptr(), cap) };
        let got = usize::try_from(got).unwrap_or(0).min(len);
        let ok = match String::from_utf16(&buf[..got]) {
            Ok(text) => PHRASE.with(|p| phrase_ok(&text, &p.borrow())),
            Err(_) => false,
        };
        buf.iter_mut().for_each(|u| *u = 0);
        ok
    }

    unsafe extern "system" fn wnd_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_COMMAND => match wp & 0xffff {
                ID_OK => {
                    let a = if typed_now() {
                        Answer::Typed
                    } else {
                        Answer::Mistyped
                    };
                    end(h, a);
                    return 0;
                }
                ID_CANCEL => {
                    end(h, Answer::Cancelled);
                    return 0;
                }
                _ => {}
            },
            WM_TIMER if wp == TIMER => {
                end(h, Answer::TimedOut);
                return 0;
            }
            WM_CLOSE => {
                end(h, Answer::Cancelled);
                return 0;
            }
            WM_DESTROY => {
                // SAFETY: `h` is our window, being destroyed; the timer was set on it
                unsafe { KillTimer(h, TIMER) };
                // SAFETY: ends this thread's message loop
                unsafe { PostQuitMessage(0) };
                return 0;
            }
            _ => {}
        }
        // SAFETY: the arguments Windows gave this procedure, passed on unchanged
        unsafe { DefWindowProcW(h, msg, wp, lp) }
    }

    /// A child control of `parent` in `font`.
    fn child(
        parent: HWND,
        class: &str,
        text: &str,
        style: u32,
        at: [i32; 4],
        id: usize,
        font: HFONT,
    ) -> HWND {
        let class = wide(class);
        let text = wide(text);
        // SAFETY: both strings are NUL-ended UTF-16 that live for the call; `parent` is our live
        // window; a child's menu handle is its control id
        let h = unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                text.as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                at[0],
                at[1],
                at[2],
                at[3],
                parent,
                id as HMENU,
                null_mut(),
                null(),
            )
        };
        if !h.is_null() && !font.is_null() {
            // SAFETY: our live control and a font of ours that outlives the window
            unsafe { SendMessageW(h, WM_SETFONT, font as usize, 0) };
        }
        h
    }

    /// The window's font: large enough to read (Andy 11-26: big, clear), the system's UI face.
    fn font() -> HFONT {
        let face = wide("Microsoft JhengHei UI");
        // SAFETY: plain values and a NUL-ended face name that lives for the call
        unsafe {
            CreateFontW(
                -22,
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                u32::from(DEFAULT_CHARSET),
                u32::from(OUT_DEFAULT_PRECIS),
                u32::from(CLIP_DEFAULT_PRECIS),
                u32::from(CLEARTYPE_QUALITY),
                u32::from(DEFAULT_PITCH),
                face.as_ptr(),
            )
        }
    }

    fn in_desktop_session() -> bool {
        // SAFETY: no arguments
        let pid = unsafe { GetCurrentProcessId() };
        let mut session: u32 = 0;
        // SAFETY: `session` is a writable u32 for the call
        let ok = unsafe { ProcessIdToSessionId(pid, &mut session) };
        ok != 0 && session != 0
    }

    pub(super) fn confirm(ask: &Ask) -> Answer {
        if !in_desktop_session() {
            return Answer::Unavailable("no_gui");
        }
        // a thread of its own: its message queue and the thread-locals above start empty and go
        // with it (a pooled caller thread would keep a stray WM_QUIT or an old edit procedure)
        let (title, body, phrase) = (
            ask.title.to_string(),
            ask.body.to_string(),
            ask.phrase.to_string(),
        );
        let timeout = ask.timeout;
        let t = std::thread::Builder::new()
            .name("aib-typed".into())
            .spawn(move || {
                let ask = Ask {
                    title: &title,
                    body: &body,
                    phrase: &phrase,
                    timeout,
                };
                on_thread(&ask)
            });
        // the window ends itself at `timeout` (its own timer), so the join is bounded
        match t {
            Ok(t) => t.join().unwrap_or(Answer::Unavailable("no_window")),
            Err(_) => Answer::Unavailable("no_window"),
        }
    }

    fn on_thread(ask: &Ask) -> Answer {
        PHRASE.with(|p| *p.borrow_mut() = ask.phrase.to_string());
        let font = font();
        let a = window(ask, font);
        if !font.is_null() {
            // SAFETY: our font; the window that used it is gone
            unsafe { DeleteObject(font) };
        }
        PHRASE.with(|p| p.borrow_mut().clear());
        a
    }

    fn window(ask: &Ask, font: HFONT) -> Answer {
        // SAFETY: no module name: this program's own handle
        let module = unsafe { GetModuleHandleW(null()) };
        let class = wide("AibTypedConfirm");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: module,
            lpszClassName: class.as_ptr(),
            ..WNDCLASSW::default()
        };
        // SAFETY: a class structure and name that live across the call (a second register of the
        // same class fails harmlessly: the first one stays)
        unsafe { RegisterClassW(&wc) };
        let (w, hgt) = (640, 480);
        // SAFETY: no arguments
        let sx = unsafe { GetSystemMetrics(SM_CXSCREEN) };
        // SAFETY: no arguments
        let sy = unsafe { GetSystemMetrics(SM_CYSCREEN) };
        let title = wide(ask.title);
        // SAFETY: the class registered above and strings that live across the call
        let win = unsafe {
            CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT,
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
                ((sx - w) / 2).max(0),
                ((sy - hgt) / 2).max(0),
                w,
                hgt,
                null_mut(),
                null_mut(),
                module,
                null(),
            )
        };
        if win.is_null() {
            return Answer::Unavailable("no_window");
        }
        let body = format!(
            "{}\r\n\r\n請自己打「{}」(不能貼上)",
            ask.body.replace('\n', "\r\n"),
            ask.phrase
        );
        // a read-only box that scrolls, so every risk can be read before typing (f163c
        // REVIEW-cleanlog-r3 L1: a fixed STATIC cut the third item off)
        let shown = child(
            win,
            "EDIT",
            &body,
            body_style(),
            [20, 16, w - 50, hgt - 170],
            ID_BODY,
            font,
        );
        if shown.is_null() {
            // the risks not shown: nothing to type under
            // SAFETY: our live window
            unsafe { DestroyWindow(win) };
            return Answer::Unavailable("no_window");
        }
        let edit_style = WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32;
        let edit = child(
            win,
            "EDIT",
            "",
            edit_style,
            [20, hgt - 145, w - 50, 36],
            ID_EDIT,
            font,
        );
        let ok_style = WS_TABSTOP | BS_DEFPUSHBUTTON as u32;
        child(
            win,
            "BUTTON",
            "確定",
            ok_style,
            [w - 270, hgt - 95, 110, 38],
            ID_OK,
            font,
        );
        let cancel_style = WS_TABSTOP | BS_PUSHBUTTON as u32;
        child(
            win,
            "BUTTON",
            "取消",
            cancel_style,
            [w - 150, hgt - 95, 110, 38],
            ID_CANCEL,
            font,
        );
        if edit.is_null() {
            // SAFETY: our live window
            unsafe { DestroyWindow(win) };
            return Answer::Unavailable("no_window");
        }
        EDIT.with(|e| e.set(edit));
        let mine = edit_proc as *const () as isize;
        // SAFETY: `edit` is our live edit control; its procedure is replaced by ours, which passes
        // every message but paste on to the saved one
        let old = unsafe { SetWindowLongPtrW(edit, GWLP_WNDPROC, mine) };
        if old == 0 {
            // SAFETY: our live window
            unsafe { DestroyWindow(win) };
            return Answer::Unavailable("no_subclass");
        }
        // SAFETY: `old` is what SetWindowLongPtrW returned for GWLP_WNDPROC: the edit control's
        // own window procedure (non-zero, checked above)
        let old_proc = unsafe { std::mem::transmute::<isize, WNDPROC>(old) };
        EDIT_PROC.with(|p| p.set(old_proc));
        let ms = u32::try_from(ask.timeout.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: a timer on our live window, no callback (WM_TIMER comes to wnd_proc)
        let timer = unsafe { SetTimer(win, TIMER, ms, None) };
        if timer == 0 {
            // no time limit: a window nobody answers would hold the one typing slot for good
            // (3e53b REVIEW-typed-6770f-3e53b-9ff94a48 L1)
            // SAFETY: our live window
            unsafe { DestroyWindow(win) };
            return Answer::Unavailable("no_timer");
        }
        // SAFETY: our own window; Windows may refuse a background process the foreground
        unsafe { SetForegroundWindow(win) };
        // SAFETY: the edit control of our window takes the keys
        unsafe { SetFocus(edit) };
        let mut msg = MSG::default();
        // SAFETY: (loop) this thread's own queue and a live MSG; ends at WM_QUIT (0) or an error (-1)
        while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
            // SAFETY: our live window and a message just read: Tab, Enter (OK) and Esc (Cancel)
            let dialog = unsafe { IsDialogMessageW(win, &msg) };
            if dialog != 0 {
                continue;
            }
            // SAFETY: a message just read from this thread's queue
            unsafe { TranslateMessage(&msg) };
            // SAFETY: the same message
            unsafe { DispatchMessageW(&msg) };
        }
        RESULT.with(Cell::take).unwrap_or(Answer::Cancelled)
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod imp {
    use super::{Answer, Ask};
    pub(super) fn confirm(_ask: &Ask) -> Answer {
        Answer::Unavailable("unsupported")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T1 / N3: only the very phrase counts.
    #[test]
    fn only_the_very_phrase_is_typed() {
        let p = "紅色刪除";
        assert!(phrase_ok("紅色刪除", p));
        for bad in [
            "",
            "紅色刪",
            "紅色刪除 ",
            " 紅色刪除",
            "紅色\u{3000}刪除",
            "紅色刪除\u{3000}",
            "紅\u{200b}色刪除",
            "紅色刪除\u{200d}",
            "红色删除",
            "紅色刪除\n",
            "\r\n紅色刪除",
            "紅色刪除紅色刪除",
        ] {
            assert!(!phrase_ok(bad, p), "reason: typed_taken {bad:?}");
        }
        assert!(!phrase_ok("", ""), "reason: empty_phrase_taken");
    }

    /// An empty phrase or no time asks nothing: unavailable, never typed.
    #[test]
    fn nothing_to_type_is_unavailable() {
        let ask = |phrase, secs| Ask {
            title: "t",
            body: "b",
            phrase,
            timeout: Duration::from_secs(secs),
        };
        assert_eq!(
            confirm_typed(&ask("", 10)),
            Answer::Unavailable("unsupported")
        );
        assert_eq!(
            confirm_typed(&ask("紅色刪除", 0)),
            Answer::Unavailable("unsupported")
        );
    }

    /// The risks' box scrolls and cannot be typed in (f163c REVIEW-cleanlog-r3 L1).
    #[cfg(windows)]
    #[test]
    fn the_risks_box_scrolls_and_is_read_only() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ES_MULTILINE, ES_READONLY, WS_VSCROLL};
        let st = imp::body_style();
        for (bit, why) in [
            (ES_MULTILINE as u32, "multiline"),
            (ES_READONLY as u32, "read_only"),
            (WS_VSCROLL, "scroll_bar"),
        ] {
            assert_eq!(st & bit, bit, "reason: risks_box_not_{why}");
        }
    }

    /// The window itself, by hand on a Mac / Windows desktop (f163c H10): type it, mistype it,
    /// cancel, wait two minutes, paste (Windows: nothing; macOS: pasted, then OK ⇒ typed).
    #[test]
    #[ignore = "owner-present: shows a window"]
    fn the_window_by_hand() {
        let a = confirm_typed(&Ask {
            title: "紅色刪除 1 項(測試)",
            // ten items: the box scrolls to the last one (f163c REVIEW-cleanlog-r3 L1)
            body: &(1..=10)
                .map(|i| format!("{i}. 刪了會失去什麼:測試 {i}\n   能不能救回:7 天內可從 AIB 垃圾桶救回\n   建議先做:沒有"))
                .collect::<Vec<_>>()
                .join("\n"),
            phrase: "紅色刪除",
            timeout: Duration::from_secs(60),
        });
        eprintln!("T1-HAND {a:?}");
    }
}
