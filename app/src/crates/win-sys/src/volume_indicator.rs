//! Windows' volume indicator for a volume change made on the headphones
//! (issue #900)
//!
//! Windows shows its volume indicator only for its volume keys; setting a
//! device's volume shows nothing. So a pair of volume keys is sent that
//! leaves the level where it was: Volume Down then Volume Up near the top
//! (no step lost at 100%), Volume Up then Volume Down below. A key may
//! round the level to Windows' 2% steps: the caller sets its exact level
//! again once the keys are through ([`SETTLE`]).
//!
//! The keys act on the default output device only, and they unmute it. A
//! watcher that keeps a device muted asks [`keys_in_flight`] and mutes it
//! again without taking that for the user's key.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, SendInput,
    VIRTUAL_KEY, VK_VOLUME_DOWN, VK_VOLUME_UP,
};

/// How long the keys sent take to arrive at the volume (Windows handles them
/// in the shell, after SendInput returns)
pub const SETTLE: Duration = Duration::from_millis(500);

/// When the last pair was sent
static SENT: Mutex<Option<Instant>> = Mutex::new(None);

/// Keys sent here may still change the default output's volume or mute
pub fn keys_in_flight() -> bool {
    SENT.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|at| at.elapsed() < SETTLE)
}

/// Shows Windows' volume indicator with a pair of volume keys. `high`: the
/// level is in the upper half (Volume Down goes first). Fails when the
/// input was blocked (another desktop is active, e.g. the lock screen or a
/// UAC prompt, or a higher-integrity window has the focus).
pub fn show(high: bool) -> windows::core::Result<()> {
    let (first, second) = if high { (VK_VOLUME_DOWN, VK_VOLUME_UP) } else { (VK_VOLUME_UP, VK_VOLUME_DOWN) };
    let key = |vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: KEYEVENTF_EXTENDEDKEY | flags, ..Default::default() } },
    };
    let inputs = [
        key(first, KEYBD_EVENT_FLAGS(0)),
        key(first, KEYEVENTF_KEYUP),
        key(second, KEYBD_EVENT_FLAGS(0)),
        key(second, KEYEVENTF_KEYUP),
    ];
    // Before sending: a watcher may see the unmute before SendInput returns
    *SENT.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    // SAFETY: `inputs` is a valid slice of keyboard INPUTs and the size
    // passed is that of one INPUT, as SendInput requires.
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        let e = windows::core::Error::from_thread();
        tracing::debug!("volume indicator: SendInput sent {sent} of {} ({e})", inputs.len());
        return Err(e);
    }
    Ok(())
}
