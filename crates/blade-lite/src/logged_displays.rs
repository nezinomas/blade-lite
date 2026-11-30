//! Logs each display mode Windows is asked for, with its result (ticket
//! 306): a failure alone does not show whether the app changed the rate
//! before a black screen. Which path asked is not said; the lines around
//! it (a wake, a click) tell it. A set refused before Windows is asked
//! (a rate not offered, no panel) is not logged here, and a failed set
//! also gets its caller's own line.

use std::io;

use platform::{Display, DisplayApi, DisplayMode, ModeLife};

use crate::report;

/// The displays `D`, with each mode set logged. Reads are passed on as
/// they are.
pub struct LoggedDisplays<D>(pub D);

impl<D: DisplayApi> DisplayApi for LoggedDisplays<D> {
    fn displays(&self) -> io::Result<Vec<Display>> {
        self.0.displays()
    }

    fn layout(&self) -> io::Result<Vec<(String, i32)>> {
        self.0.layout()
    }

    fn set_mode(&mut self, name: &str, mode: DisplayMode, life: ModeLife) -> io::Result<()> {
        let result = self.0.set_mode(name, mode, life);
        report(&mode_set_line(name, mode, life, &result));
        result
    }

    fn saved_mode(&self, name: &str) -> Option<DisplayMode> {
        self.0.saved_mode(name)
    }
}

/// The log line for setting display `name` to `mode`.
#[must_use]
pub fn mode_set_line(
    name: &str,
    mode: DisplayMode,
    life: ModeLife,
    result: &io::Result<()>,
) -> String {
    let saved = match life {
        ModeLife::Saved => "saved",
        ModeLife::UntilRestart => "not saved",
    };
    let outcome = match result {
        Ok(()) => "done".to_owned(),
        Err(error) => format!("failed: {error}"),
    };
    format!(
        "setting {name} to {} Hz ({} x {}, {saved} for a restart): {outcome}",
        mode.hz, mode.width, mode.height
    )
}
