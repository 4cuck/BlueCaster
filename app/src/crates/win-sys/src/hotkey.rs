//! A system-wide shortcut key (RegisterHotKey) on a thread of its own: the
//! key works whatever window has the focus, a full screen game too. Used for
//! Settings > Shortcut keys.
//!
//! A key is written as "ctrl+alt+r": modifiers ctrl, alt, shift, win, then
//! one key: a letter, a digit, F1..F24, space, an arrow (up, down, left,
//! right), insert, delete, home, end, pageup or pagedown. RegisterHotKey
//! fails when another program has the same combination:
//! [`Hotkey::register`] then returns the error and nothing is held.

use std::sync::mpsc;
use std::thread::JoinHandle;

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey,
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
const NAMED_KEYS: [(&str, u32); 11] = [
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
];

/// A key name a shortcut can end with ("r", "f9", "pageup")
pub fn is_key_name(key: &str) -> bool {
    virtual_key(&key.to_ascii_lowercase()).is_some()
}

/// A letter, a digit, F1..F24 or one of [`NAMED_KEYS`] -> its virtual key
/// code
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
}
