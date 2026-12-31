use std::time::{Duration, Instant};

use blade_core::{POWER_KEY_PAUSE, StepPause};

#[test]
fn a_first_step_goes() {
    assert!(StepPause::new().allows(Instant::now()));
}

#[test]
fn a_second_step_inside_the_pause_is_dropped() {
    // Fn + numpad Enter with Ctrl, Alt and Shift held is seen by both the key
    // reports and the shortcut: one press, one step.
    let mut pause = StepPause::new();
    let now = Instant::now();

    assert!(pause.allows(now));
    assert!(!pause.allows(now + POWER_KEY_PAUSE.saturating_sub(Duration::from_millis(1))));
}

#[test]
fn a_step_after_the_pause_goes() {
    let mut pause = StepPause::new();
    let now = Instant::now();

    assert!(pause.allows(now));
    assert!(pause.allows(now + POWER_KEY_PAUSE));
}

#[test]
fn a_dropped_step_does_not_start_the_pause_again() {
    // A hammered key steps every pause, not never.
    let mut pause = StepPause::new();
    let now = Instant::now();

    assert!(pause.allows(now));
    assert!(!pause.allows(now + POWER_KEY_PAUSE / 2));
    assert!(pause.allows(now + POWER_KEY_PAUSE));
}
