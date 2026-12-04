//! What each tray menu item does.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use blade_core::{autostart, set_autostart};
use blade_lite::{AutostartItem, ShownErrors, autostart_item, report, takeover_note};
use platform::WindowsRegistry;

use crate::tray::{Tray, TrayAction};
use crate::{SHELL, TRAY};

thread_local! {
    /// The last autostart warning, so each one is logged once, not on each
    /// menu open. No warning clears it, so one that comes back is logged.
    static AUTOSTART_SAID: RefCell<ShownErrors> = RefCell::new(ShownErrors::default());
    /// When the tray menu last opened, until the next poll logs it.
    static MENU_OPENED: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Notes a tray menu open at `now`, for the next poll's line (ticket 308).
fn menu_opened_at(now: Instant) {
    MENU_OPENED.with(|opened| opened.set(Some(now)));
}

/// The line of the first poll after a tray menu open, at `now`, once per
/// open (a later open before the poll wins). tray-icon shows the menu
/// with `TrackPopupMenu`, which waits in Windows' menu loop, and says
/// nothing at its close. The poll timer kept running in that loop
/// (`docs/NOTES.md`, laptop check 24), so a time well past the 1 s poll
/// shows only that the loop was held after the open (by the menu, the
/// autostart read at the open or other work: not proven; a sleep may
/// add to it, whether `Instant` counts one is not checked, `NOTES.md`).
/// A short one does not clear the menu for a later hold, as it may
/// still be open.
fn take_poll_after_menu_line(now: Instant) -> Option<String> {
    let opened = MENU_OPENED.with(Cell::take)?;
    let ms = now.saturating_duration_since(opened).as_millis();
    Some(format!(
        "the first poll after the tray menu opened ran {ms} ms after it"
    ))
}

/// Logs the line of the first poll after a tray menu open (ticket 308).
pub fn log_poll_after_menu() {
    if let Some(line) = take_poll_after_menu_line(Instant::now()) {
        report(&line);
    }
}

/// How "Start with Windows" should show, read from the Run key now. Not
/// ticked if it can't be read. A warning is logged once, not on each read.
pub fn autostart_shown() -> AutostartItem {
    let read = std::env::current_exe()
        .map_err(|error| error.to_string())
        .and_then(|exe| autostart(&WindowsRegistry, &exe).map_err(|error| error.to_string()));
    let item = autostart_item(&read);
    AUTOSTART_SAID.with(|said| {
        if let Some(text) = said
            .borrow_mut()
            .new_text(item.warning.as_deref().unwrap_or_default())
        {
            report(text);
        }
    });
    item
}

/// Turns autostart on or off as the tray tick now says. Either way the
/// item then shows what the registry holds.
fn sync_autostart(tray: &Tray) {
    let on = tray.autostart_ticked();
    let set = std::env::current_exe()
        .map_err(|error| error.to_string())
        .and_then(|exe| {
            let before = autostart(&WindowsRegistry, &exe).map_err(|error| error.to_string());
            if let Some(note) = takeover_note(&before, on) {
                report(&note);
            }
            set_autostart(on, &mut WindowsRegistry, &exe).map_err(|error| error.to_string())
        });
    if let Err(error) = set {
        report(&format!("could not set autostart: {error}"));
    }
    tray.show_autostart(&autostart_shown());
}

pub fn on_tray(action: TrayAction) {
    match action {
        TrayAction::Quit => {
            let _ = slint::quit_event_loop();
            return;
        }
        TrayAction::Autostart => {
            if let Some(tray) = TRAY.with(|cell| cell.borrow().clone()) {
                sync_autostart(&tray);
            }
            return;
        }
        TrayAction::MenuOpening => {
            // Ticket 308: to tell whether the open menu holds the loop.
            report("the tray menu is opening");
            menu_opened_at(Instant::now());
            if let Some(tray) = TRAY.with(|cell| cell.borrow().clone()) {
                tray.show_autostart(&autostart_shown());
            }
            return;
        }
        _ => {}
    }
    let Some(shell) = SHELL.with(|cell| cell.borrow().clone()) else {
        return;
    };
    match action {
        TrayAction::Clicked(icon) => shell.toggle_flyout(icon),
        TrayAction::OpenWindow => {
            // So a log can tell a user's open from one at login (ticket 301).
            report("the tray menu opens the window");
            shell.show_window();
        }
        // Handled above; listed so the match stays whole.
        TrayAction::Quit | TrayAction::Autostart | TrayAction::MenuOpening => {}
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{menu_opened_at, take_poll_after_menu_line};

    #[test]
    fn with_no_menu_open_a_poll_logs_nothing() {
        assert_eq!(take_poll_after_menu_line(Instant::now()), None);
    }

    #[test]
    fn only_the_first_poll_after_a_menu_open_says_how_long_after_it_ran() {
        let opened = Instant::now();
        menu_opened_at(opened);

        let first = take_poll_after_menu_line(opened + Duration::from_millis(9046));
        let second = take_poll_after_menu_line(opened + Duration::from_secs(10));

        assert_eq!(
            first.as_deref(),
            Some("the first poll after the tray menu opened ran 9046 ms after it")
        );
        assert_eq!(second, None);
    }

    #[test]
    fn a_later_open_before_the_poll_wins() {
        let first = Instant::now();
        menu_opened_at(first);
        menu_opened_at(first + Duration::from_millis(700));

        let line = take_poll_after_menu_line(first + Duration::from_millis(1000));

        assert_eq!(
            line.as_deref(),
            Some("the first poll after the tray menu opened ran 300 ms after it")
        );
    }
}
