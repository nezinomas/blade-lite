//! Each display mode the app sets is logged with its result (ticket 306).

use std::cell::Cell;
use std::fs;
use std::io;

use blade_core::Log;
use blade_lite::{LoggedDisplays, mode_set_line, open_quiet_log};
use platform::{Display, DisplayApi, DisplayMode, ModeLife};

const MODE: DisplayMode = DisplayMode {
    width: 3840,
    height: 2400,
    hz: 60,
};

/// Takes or refuses each set, as `refuse` says.
struct Fake {
    refuse: Cell<bool>,
}

impl DisplayApi for Fake {
    fn displays(&self) -> io::Result<Vec<Display>> {
        Ok(Vec::new())
    }

    fn set_mode(&mut self, _name: &str, _mode: DisplayMode, _life: ModeLife) -> io::Result<()> {
        if self.refuse.get() {
            Err(io::Error::other("ChangeDisplaySettingsExW returned -1"))
        } else {
            Ok(())
        }
    }

    fn saved_mode(&self, _name: &str) -> Option<DisplayMode> {
        None
    }
}

#[test]
fn a_set_that_works_says_the_mode_and_that_it_is_not_saved() {
    let line = mode_set_line(r"\\.\DISPLAY1", MODE, ModeLife::UntilRestart, &Ok(()));
    assert_eq!(
        line,
        r"setting \\.\DISPLAY1 to 60 Hz (3840 x 2400, not saved for a restart): done"
    );
}

#[test]
fn a_saved_set_that_fails_says_the_error() {
    let error = Err(io::Error::other("ChangeDisplaySettingsExW returned -1"));
    let line = mode_set_line(r"\\.\DISPLAY1", MODE, ModeLife::Saved, &error);
    assert_eq!(
        line,
        r"setting \\.\DISPLAY1 to 60 Hz (3840 x 2400, saved for a restart): failed: ChangeDisplaySettingsExW returned -1"
    );
}

#[test]
fn each_set_goes_to_the_log_and_keeps_its_result() {
    let dir = tempfile::tempdir().unwrap();
    let path = Log::path_in(dir.path());
    assert!(open_quiet_log(Log::new(path.clone())));
    let mut displays = LoggedDisplays(Fake {
        refuse: Cell::new(false),
    });

    assert!(displays.set_mode("A", MODE, ModeLife::UntilRestart).is_ok());
    displays.0.refuse.set(true);
    assert!(displays.set_mode("B", MODE, ModeLife::Saved).is_err());

    let log = fs::read_to_string(path).unwrap();
    assert!(log.contains("setting A to 60 Hz"), "{log}");
    assert!(log.contains("not saved for a restart): done"), "{log}");
    assert!(log.contains("setting B to 60 Hz"), "{log}");
    assert!(
        log.contains("failed: ChangeDisplaySettingsExW returned -1"),
        "{log}"
    );
}
