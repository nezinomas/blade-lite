//! The power-mode shortcut, Ctrl + Alt + Shift + Enter, with
//! `RegisterHotKey`: no keyboard hook. Windows gives the keys to the app,
//! not to the window in front.

use std::io;
use std::ptr::null_mut;

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey, VK_RETURN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

/// The shortcut's id, unique in this thread.
const POWER_SHORTCUT: i32 = 1;

/// Takes Ctrl + Alt + Shift + Enter (either Enter) for the calling thread
/// and calls `on_press` at each press, until it returns false. A held key
/// gives one press (`MOD_NOREPEAT`). Blocks: run it on a thread of its
/// own.
///
/// # Errors
///
/// The Windows error if the shortcut is refused (1409 when another app
/// has it) or the message read fails.
pub fn follow_power_shortcut(mut on_press: impl FnMut() -> bool) -> io::Result<()> {
    // SAFETY: no window, so the presses come to this thread's queue.
    let taken = unsafe {
        RegisterHotKey(
            null_mut(),
            POWER_SHORTCUT,
            MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT,
            u32::from(VK_RETURN),
        )
    };
    if taken == 0 {
        return Err(io::Error::last_os_error());
    }
    let read = read_presses(&mut on_press);
    // SAFETY: the shortcut this thread took above.
    unsafe { UnregisterHotKey(null_mut(), POWER_SHORTCUT) };
    read
}

/// Reads this thread's shortcut messages until `on_press` returns false
/// or a quit message comes.
fn read_presses(on_press: &mut impl FnMut() -> bool) -> io::Result<()> {
    // SAFETY: all zero is a valid message.
    let mut message: MSG = unsafe { std::mem::zeroed() };
    loop {
        // SAFETY: a message this function owns; no window: this thread's
        // own. A quit message comes whatever the filter.
        let got = unsafe { GetMessageW(&raw mut message, null_mut(), WM_HOTKEY, WM_HOTKEY) };
        match got {
            -1 => return Err(io::Error::last_os_error()),
            0 => return Ok(()),
            _ => {}
        }
        if is_press(message.message, message.wParam) && !on_press() {
            return Ok(());
        }
    }
}

/// Whether a message is a press of the power-mode shortcut.
fn is_press(message: u32, id: usize) -> bool {
    message == WM_HOTKEY && i32::try_from(id) == Ok(POWER_SHORTCUT)
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        PostQuitMessage, PostThreadMessageW, WM_KEYDOWN,
    };

    use super::*;

    /// Posts a shortcut message with `id` to this thread's queue, as
    /// Windows does for a press. No shortcut is taken. The test thread
    /// gets a queue at its first user32 call; with one test thread all
    /// tests share it, so each test reads all it posts, up to its quit.
    fn post_press(id: usize) {
        // SAFETY: takes plain values; the queue is this thread's own.
        let posted = unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_HOTKEY, id, 0) };
        assert_ne!(posted, 0);
    }

    fn post_quit() {
        // SAFETY: takes an exit code by value.
        unsafe { PostQuitMessage(0) };
    }

    #[test]
    fn the_shortcut_message_is_a_press() {
        assert!(is_press(WM_HOTKEY, 1));
    }

    #[test]
    fn another_id_or_message_is_not() {
        assert!(!is_press(WM_HOTKEY, 2));
        assert!(!is_press(WM_KEYDOWN, 1));
    }

    #[test]
    fn each_press_of_the_shortcut_is_called_until_a_quit() {
        post_press(1);
        post_press(2);
        post_press(1);
        post_quit();
        let mut presses = 0;

        let read = read_presses(&mut || {
            presses += 1;
            true
        });

        assert!(read.is_ok());
        assert_eq!(presses, 2);
    }

    #[test]
    fn a_false_from_the_press_ends_the_reads() {
        post_press(1);
        post_press(1);
        post_quit();
        let mut presses = 0;

        let read = read_presses(&mut || {
            presses += 1;
            false
        });

        assert!(read.is_ok());
        assert_eq!(presses, 1);
        // The reads stopped before the second press: drain it and the quit.
        assert!(read_presses(&mut || true).is_ok());
    }
}
