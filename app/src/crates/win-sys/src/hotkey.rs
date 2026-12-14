//! A system-wide shortcut key (RegisterHotKey) on a thread of its own: the
//! key works whatever window has the focus, a full screen game too. Used for
//! Settings > Shortcut keys.
//!
//! A key is written as "ctrl+alt+r": modifiers ctrl, alt, shift, win, then
//! one key: a letter, a digit, F1..F24, space, an arrow (up, down, left,
//! right), insert, delete, home, end, pageup or pagedown, or a numpad key
//! (num0..num9, numadd, numsubtract, nummultiply, numdivide, numdecimal; a
//! digit alone is the one above the letters). RegisterHotKey
//! fails when another program has the same combination:
//! [`Hotkey::register`] then returns the error and nothing is held.

use std::sync::mpsc;
use std::thread::JoinHandle;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey,
    UnregisterHotKey, VkKeyScanW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetMessageW, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, WM_HOTKEY, WM_QUIT,
};

/// The id of our one key on its thread
const HOTKEY_ID: i32 = 1;

/// A key as RegisterHotKey takes it: the modifiers and the virtual key
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeySpec {
    pub modifiers: u32,
    pub vk: u32,
}

/// Reads "ctrl+alt+r" (any case, spaces allowed). None for an empty text, a
/// key without a modifier (it would steal a plain key) or an unknown name.
pub fn parse(spec: &str) -> Option<KeySpec> {
    let mut modifiers = 0u32;
    let mut vk = None;
    for part in spec.split('+').map(|p| p.trim().to_ascii_lowercase()) {
        match part.as_str() {
            "ctrl" | "control" => modifiers |= MOD_CONTROL.0,
            "alt" => modifiers |= MOD_ALT.0,
            "shift" => modifiers |= MOD_SHIFT.0,
            "win" => modifiers |= MOD_WIN.0,
            key if vk.is_none() => vk = Some(virtual_key(key)?),
            _ => return None,
        }
    }
    let vk = vk?;
    (modifiers != 0).then_some(KeySpec { modifiers, vk })
}

/// The same key always written the same way: "Alt + Ctrl + R" ->
/// "ctrl+alt+r" (modifiers as ctrl, alt, shift, win). None as for [`parse`].
pub fn normalize(spec: &str) -> Option<String> {
    parse(spec)?;
    let parts: Vec<String> = spec.split('+').map(|p| p.trim().to_ascii_lowercase()).collect();
    let has = |names: &[&str]| parts.iter().any(|p| names.contains(&p.as_str()));
    let mut out: Vec<&str> = Vec::new();
    for (names, name) in
        [(&["ctrl", "control"][..], "ctrl"), (&["alt"], "alt"), (&["shift"], "shift"), (&["win"], "win")]
    {
        if has(names) {
            out.push(name);
        }
    }
    let key = parts.iter().find(|p| !matches!(p.as_str(), "ctrl" | "control" | "alt" | "shift" | "win"))?;
    out.push(key);
    Some(out.join("+"))
}

/// The key names other than letters, digits and F keys, with their virtual
/// key codes
const NAMED_KEYS: [(&str, u32); 26] = [
    ("space", 0x20),
    ("pageup", 0x21),
    ("pagedown", 0x22),
    ("end", 0x23),
    ("home", 0x24),
    ("left", 0x25),
    ("up", 0x26),
    ("right", 0x27),
    ("down", 0x28),
    ("insert", 0x2D),
    ("delete", 0x2E),
    // The numpad: VK_NUMPAD0..9, VK_MULTIPLY, VK_ADD, VK_SUBTRACT,
    // VK_DECIMAL, VK_DIVIDE. Windows sends the digits and the decimal key
    // only while Num Lock is on; with Num Lock off they are the navigation
    // keys above.
    ("num0", 0x60),
    ("num1", 0x61),
    ("num2", 0x62),
    ("num3", 0x63),
    ("num4", 0x64),
    ("num5", 0x65),
    ("num6", 0x66),
    ("num7", 0x67),
    ("num8", 0x68),
    ("num9", 0x69),
    ("nummultiply", 0x6A),
    ("numadd", 0x6B),
    ("numsubtract", 0x6D),
    ("numdecimal", 0x6E),
    ("numdivide", 0x6F),
];

/// A key name a shortcut can end with ("r", "f9", "pageup", "num1")
pub fn is_key_name(key: &str) -> bool {
    virtual_key(&key.to_ascii_lowercase()).is_some()
}

/// A numpad digit, num0..num9: with Alt alone it types an Alt code
/// (Alt+0233), which such a shortcut would take from every app
pub fn is_numpad_digit(key: &str) -> bool {
    matches!(virtual_key(&key.to_ascii_lowercase()), Some(0x60..=0x69))
}

/// The numpad key a key press came from: `key` is the text a window got for
/// the press ("1", "+", ".") and `is_down` tells whether a virtual key is
/// held at that moment. "1" with VK_NUMPAD1 held -> "num1"; None for a key
/// of the main keyboard. When a main-keyboard key that types the same text
/// is held too, that key wins: a numpad key resting down does not turn the
/// top-row 1 into Num 1.
pub fn numpad_key(key: &str, is_down: impl Fn(u32) -> bool) -> Option<&'static str> {
    // The numpad key, and the main-keyboard keys with the same text in
    // common layouts (VK_OEM_PLUS, VK_OEM_MINUS, Shift+8, VK_OEM_1,
    // VK_OEM_2, Shift+7, VK_OEM_PERIOD, VK_OEM_COMMA)
    let (vk, main): (u32, &[u32]) = match key.as_bytes() {
        [c @ b'0'..=b'9'] => (0x60 + u32::from(c - b'0'), &[]),
        b"*" => (0x6A, &[0x38, 0xBA, 0xBB]),
        b"+" => (0x6B, &[0xBB, 0xBA]),
        b"-" => (0x6D, &[0xBD]),
        // A comma in the layouts that write decimals with one
        b"." | b"," => (0x6E, &[0xBE, 0xBC]),
        b"/" => (0x6F, &[0xBF, 0x37]),
        _ => return None,
    };
    let top_row = match key.as_bytes() {
        [c @ b'0'..=b'9'] => Some(u32::from(*c)),
        _ => None,
    };
    if !is_down(vk) || top_row.into_iter().chain(main.iter().copied()).chain(layout_key(key)).any(&is_down) {
        return None;
    }
    NAMED_KEYS.iter().find(|(_, v)| *v == vk).map(|(name, _)| *name)
}

/// The main-keyboard key that types `key` in the current keyboard layout
/// (VkKeyScanW), for layouts the list in [`numpad_key`] misses
fn layout_key(key: &str) -> Option<u32> {
    let mut chars = key.encode_utf16();
    let (Some(c), None) = (chars.next(), chars.next()) else { return None };
    // SAFETY: a plain lookup in the thread's keyboard layout
    let scan = unsafe { VkKeyScanW(c) };
    let vk = (scan as u16 & 0xFF) as u32;
    // -1: no key; the numpad itself is not the main keyboard
    (scan != -1 && !(0x60..=0x6F).contains(&vk)).then_some(vk)
}

/// Whether the virtual key `vk` is held, as the thread's messages so far
/// report it (GetKeyState): in a key-down handler, the state of that press
pub fn key_down(vk: u32) -> bool {
    // SAFETY: a plain read of this thread's keyboard state
    (unsafe { GetKeyState(vk as i32) }) < 0
}

/// A letter, a digit (the row above the letters), F1..F24 or one of
/// [`NAMED_KEYS`] -> its virtual key code
fn virtual_key(key: &str) -> Option<u32> {
    if let Some(&(_, vk)) = NAMED_KEYS.iter().find(|(name, _)| *name == key) {
        return Some(vk);
    }
    let b = key.as_bytes();
    match b {
        [c @ b'a'..=b'z'] => Some(u32::from(c.to_ascii_uppercase())),
        [c @ b'0'..=b'9'] => Some(u32::from(*c)),
        [b'f', rest @ ..] if !rest.is_empty() => {
            let n: u32 = std::str::from_utf8(rest).ok()?.parse().ok()?;
            // VK_F1 = 0x70 .. VK_F24 = 0x87
            (1..=24).contains(&n).then(|| 0x70 + n - 1)
        }
        _ => None,
    }
}

/// A registered shortcut key: unregistered when dropped
pub struct Hotkey {
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

impl Hotkey {
    /// Registers `spec` and calls `on_press` on the key's thread each time
    /// it is pressed (held down: once). Err with the reason when the text is
    /// not a key or the combination is taken.
    pub fn register(spec: &str, on_press: impl Fn() + Send + 'static) -> Result<Hotkey, String> {
        let key = parse(spec).ok_or_else(|| format!("not a shortcut key: {spec:?}"))?;
        let (tx, rx) = mpsc::channel::<Result<u32, String>>();
        let join = std::thread::Builder::new()
            .name("hotkey".into())
            .spawn(move || run(key, &tx, on_press))
            .map_err(|e| e.to_string())?;
        match rx.recv() {
            Ok(Ok(thread_id)) => Ok(Hotkey { thread_id, join: Some(join) }),
            Ok(Err(e)) => {
                let _ = join.join();
                Err(e)
            }
            Err(_) => Err("the shortcut key thread ended".into()),
        }
    }
}

impl Drop for Hotkey {
    fn drop(&mut self) {
        // SAFETY: a plain message to the key's thread, whose queue exists
        // (it was created before the thread id was reported)
        let _ = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

fn run(key: KeySpec, tx: &mpsc::Sender<Result<u32, String>>, on_press: impl Fn()) {
    let mut msg = MSG::default();
    // SAFETY: Win32 calls on this thread with a MSG of ours. PeekMessage
    // creates the thread's message queue before anyone posts to it.
    unsafe {
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        let modifiers = HOT_KEY_MODIFIERS(key.modifiers) | MOD_NOREPEAT;
        if let Err(e) = RegisterHotKey(None, HOTKEY_ID, modifiers, key.vk) {
            let _ = tx.send(Err(format!("RegisterHotKey: {e}")));
            return;
        }
        let _ = tx.send(Ok(GetCurrentThreadId()));
        // 0 = WM_QUIT, -1 = an error: both end the thread
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_HOTKEY && msg.wParam.0 == HOTKEY_ID as usize {
                on_press();
            }
        }
        let _ = UnregisterHotKey(None, HOTKEY_ID);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_keys() {
        assert_eq!(parse("ctrl+alt+r"), Some(KeySpec { modifiers: MOD_CONTROL.0 | MOD_ALT.0, vk: 0x52 }));
        assert_eq!(parse(" Ctrl + Shift + F9 "), Some(KeySpec { modifiers: MOD_CONTROL.0 | MOD_SHIFT.0, vk: 0x78 }));
        assert_eq!(parse("win+alt+0"), Some(KeySpec { modifiers: MOD_WIN.0 | MOD_ALT.0, vk: 0x30 }));
        assert_eq!(parse("ctrl+f24").map(|k| k.vk), Some(0x87));
        assert_eq!(parse("win+alt+pagedown"), Some(KeySpec { modifiers: MOD_WIN.0 | MOD_ALT.0, vk: 0x22 }));
        assert_eq!(parse("ctrl+space").map(|k| k.vk), Some(0x20));
        assert_eq!(parse("shift+alt+Up").map(|k| k.vk), Some(0x26));
    }

    #[test]
    fn writes_a_key_one_way() {
        assert_eq!(normalize("Alt + Ctrl + R").as_deref(), Some("ctrl+alt+r"));
        assert_eq!(normalize("win+shift+control+F9").as_deref(), Some("ctrl+shift+win+f9"));
        assert_eq!(normalize("alt+win+1").as_deref(), Some("alt+win+1"));
        assert_eq!(normalize("ctrl"), None);
    }

    #[test]
    fn refuses_what_is_not_a_shortcut() {
        for bad in ["", "r", "ctrl", "ctrl+alt", "ctrl+r+s", "ctrl+f25", "ctrl+f0", "ctrl+tab", "hyper+r", "space"] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    const NUMPAD: [(&str, u32); 15] = [
        ("num0", 0x60),
        ("num1", 0x61),
        ("num2", 0x62),
        ("num3", 0x63),
        ("num4", 0x64),
        ("num5", 0x65),
        ("num6", 0x66),
        ("num7", 0x67),
        ("num8", 0x68),
        ("num9", 0x69),
        ("nummultiply", 0x6A),
        ("numadd", 0x6B),
        ("numsubtract", 0x6D),
        ("numdecimal", 0x6E),
        ("numdivide", 0x6F),
    ];

    #[test]
    fn numpad_keys_have_their_own_names() {
        for (name, vk) in NUMPAD {
            assert!(is_key_name(name), "{name}");
            assert!(is_key_name(&name.to_ascii_uppercase()), "{name}");
            assert_eq!(parse(&format!("ctrl+alt+{name}")), Some(KeySpec { modifiers: MOD_CONTROL.0 | MOD_ALT.0, vk }));
            let mixed = format!("Win + Alt + {}", name.to_ascii_uppercase());
            assert_eq!(normalize(&mixed), Some(format!("alt+win+{name}")));
        }
        // A digit alone stays the one above the letters
        for d in 0..=9u32 {
            assert_eq!(parse(&format!("ctrl+alt+{d}")).map(|k| k.vk), Some(0x30 + d));
        }
        assert_eq!(normalize("alt+win+1").as_deref(), Some("alt+win+1"));
        // Not recorded any more (Alt codes), but a saved one still reads
        assert_eq!(parse("alt+num1"), Some(KeySpec { modifiers: MOD_ALT.0, vk: 0x61 }));
    }

    #[test]
    fn a_plus_is_no_key_name() {
        // '+' joins the parts: the numpad's plus is "numadd"
        for bad in ["+", "-", "*", "/", ".", "num", "num10", "numplus", "numenter"] {
            assert!(!is_key_name(bad), "{bad:?}");
        }
        for bad in ["ctrl+alt++", "ctrl+alt+-", "ctrl++", "ctrl+num", "ctrl+num1+num2"] {
            assert_eq!(parse(bad), None, "{bad:?}");
            assert_eq!(normalize(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn numpad_digits_are_num0_to_num9() {
        for (name, vk) in NUMPAD {
            assert_eq!(is_numpad_digit(name), (0x60..=0x69).contains(&vk), "{name}");
        }
        for other in ["1", "end", "r", "delete", "x", "numdecimal"] {
            assert!(!is_numpad_digit(other), "{other}");
        }
    }

    #[test]
    fn a_numpad_press_is_told_by_its_virtual_key() {
        // Held: only that virtual key
        let held = |held: u32| move |vk: u32| vk == held;
        for (name, vk) in NUMPAD {
            let text = match name {
                "nummultiply" => "*".to_owned(),
                "numadd" => "+".to_owned(),
                "numsubtract" => "-".to_owned(),
                "numdecimal" => ".".to_owned(),
                "numdivide" => "/".to_owned(),
                digit => digit[3..].to_owned(),
            };
            assert_eq!(numpad_key(&text, held(vk)), Some(name), "{name}");
            // The same text from the main keyboard
            assert_eq!(numpad_key(&text, |_| false), None, "{name}");
        }
        // A layout that writes the decimal key as a comma
        assert_eq!(numpad_key(",", held(0x6E)), Some("numdecimal"));
        // The top-row 1 while another numpad key is held
        assert_eq!(numpad_key("1", held(0x62)), None);
        // Num Lock off: the navigation key is what the window gets
        assert_eq!(numpad_key("end", held(0x61)), None);
        // A numpad key resting down while the main-keyboard key is pressed:
        // the main keyboard wins
        let both = |a: u32, b: u32| move |vk: u32| vk == a || vk == b;
        assert_eq!(numpad_key("1", both(0x61, 0x31)), None);
        assert_eq!(numpad_key("+", both(0x6B, 0xBB)), None);
        assert_eq!(numpad_key("-", both(0x6D, 0xBD)), None);
        assert_eq!(numpad_key("*", both(0x6A, 0x38)), None);
        assert_eq!(numpad_key("/", both(0x6F, 0xBF)), None);
        assert_eq!(numpad_key(".", both(0x6E, 0xBE)), None);
        // Another main-keyboard key held does not matter
        assert_eq!(numpad_key("1", both(0x61, 0x32)), Some("num1"));
    }

    /// End to end on this desktop: registers a numpad shortcut and a top-row
    /// one, presses the numpad key through SendInput and checks which fires.
    /// Presses keys system-wide, so it runs only when asked:
    /// `cargo test -p win-sys hotkey -- --ignored --test-threads=1`
    #[test]
    #[ignore = "presses keys on the desktop"]
    fn numpad_shortcut_fires_from_the_numpad() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicU32, Ordering};
        use std::time::Duration;
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
            KEYEVENTF_SCANCODE, SendInput, VIRTUAL_KEY,
        };

        /// A key by scan code, as a keyboard sends it: Windows turns a
        /// numpad scan code into VK_NUMPAD* or the navigation key by Num
        /// Lock and Shift, as for a real key
        fn scan(code: u16, extended: bool, up: bool) -> INPUT {
            let mut flags = KEYEVENTF_SCANCODE;
            if extended {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            if up {
                flags |= KEYEVENTF_KEYUP;
            }
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: code, dwFlags: flags, time: 0, dwExtraInfo: 0 },
                },
            }
        }
        fn vk(code: u16, up: bool) -> INPUT {
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(code),
                        wScan: 0,
                        dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            }
        }
        fn send(inputs: &[INPUT]) {
            // SAFETY: an array of INPUT of the size given
            let n = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
            assert_eq!(n as usize, inputs.len(), "SendInput was blocked");
            std::thread::sleep(Duration::from_millis(150));
        }
        fn numlock_on() -> bool {
            // SAFETY: a plain read of the toggle state
            unsafe { GetKeyState(0x90) & 1 != 0 }
        }
        fn set_numlock(on: bool) {
            if numlock_on() != on {
                send(&[vk(0x90, false), vk(0x90, true)]);
            }
            assert_eq!(numlock_on(), on, "Num Lock did not change");
        }
        // Ctrl, Alt, Shift (left ones) and numpad 7 (Home) / 1 (End) by scan code
        const CTRL: u16 = 0x1D;
        const ALT: u16 = 0x38;
        const SHIFT: u16 = 0x2A;
        const NUM7: u16 = 0x47;
        const NUM1: u16 = 0x4F;
        const TOP7: u16 = 0x08;
        fn press(mods: &[u16], key: u16) {
            let mut seq: Vec<INPUT> = mods.iter().map(|&m| scan(m, false, false)).collect();
            seq.push(scan(key, false, false));
            seq.push(scan(key, false, true));
            seq.extend(mods.iter().rev().map(|&m| scan(m, false, true)));
            send(&seq);
        }
        fn counter(spec: &str) -> (Hotkey, Arc<AtomicU32>) {
            let n = Arc::new(AtomicU32::new(0));
            let c = n.clone();
            let key = Hotkey::register(spec, move || {
                c.fetch_add(1, Ordering::SeqCst);
            })
            .unwrap_or_else(|e| panic!("{spec}: {e}"));
            (key, n)
        }

        let was_on = numlock_on();
        let result = std::panic::catch_unwind(|| {
            let (_num7, num7) = counter("ctrl+alt+num7");
            let (_top7, top7) = counter("ctrl+alt+7");
            let (_home, home) = counter("ctrl+alt+home");
            let (_end, end) = counter("ctrl+alt+end");
            let (_shift_num1, shift_num1) = counter("ctrl+alt+shift+num1");

            // Num Lock on: numpad 7 is VK_NUMPAD7
            set_numlock(true);
            press(&[CTRL, ALT], NUM7);
            assert_eq!(num7.load(Ordering::SeqCst), 1, "numpad shortcut, Num Lock on");
            assert_eq!(top7.load(Ordering::SeqCst), 0, "top-row shortcut from the numpad");
            assert_eq!(home.load(Ordering::SeqCst), 0, "Home from the numpad, Num Lock on");
            // The 7 above the letters fires only its own shortcut
            press(&[CTRL, ALT], TOP7);
            assert_eq!(top7.load(Ordering::SeqCst), 1, "top-row shortcut");
            assert_eq!(num7.load(Ordering::SeqCst), 1, "numpad shortcut from the top row");

            // Shift with Num Lock on: Windows sends End without Shift
            press(&[CTRL, ALT, SHIFT], NUM1);
            assert_eq!(shift_num1.load(Ordering::SeqCst), 0, "Shift + numpad digit as recorded");
            assert_eq!(end.load(Ordering::SeqCst), 1, "Shift + numpad 1, Num Lock on");

            // Num Lock off: numpad 7 is Home
            set_numlock(false);
            press(&[CTRL, ALT], NUM7);
            assert_eq!(num7.load(Ordering::SeqCst), 1, "numpad shortcut, Num Lock off");
            assert_eq!(home.load(Ordering::SeqCst), 1, "Home from the numpad, Num Lock off");
            assert_eq!(top7.load(Ordering::SeqCst), 1, "top-row shortcut from the numpad, Num Lock off");
        });
        set_numlock(was_on);
        if let Err(e) = result {
            std::panic::resume_unwind(e);
        }
    }
}
