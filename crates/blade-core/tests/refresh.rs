//! The refresh rates on offer, over a fake display list.

mod common;

use blade_core::{DisplayError, RefreshRate, panel_inactive, refresh_rates, set_refresh_rate};
use common::{FakeDisplays, mode, monitor, panel};
use platform::ModeLife;

fn rates(hz: &[u32]) -> Vec<RefreshRate> {
    hz.iter().copied().map(RefreshRate).collect()
}

#[test]
fn the_4k_mode_offers_the_rates_of_its_resolution() {
    let api = FakeDisplays::new(Some(vec![panel(mode(3840, 2400, 240))]));

    assert_eq!(refresh_rates(&api).unwrap(), rates(&[60, 120, 240]));
}

#[test]
fn the_fhd_mode_offers_the_rates_of_its_resolution() {
    let api = FakeDisplays::new(Some(vec![panel(mode(1920, 1200, 440))]));

    assert_eq!(refresh_rates(&api).unwrap(), rates(&[60, 120, 240, 440]));
}

#[test]
fn the_panel_is_picked_by_technology_not_by_order() {
    let api = FakeDisplays::new(Some(vec![monitor(), panel(mode(3840, 2400, 60))]));

    assert_eq!(refresh_rates(&api).unwrap(), rates(&[60, 120, 240]));
}

#[test]
fn each_rate_is_offered_once_and_in_order() {
    let mut display = panel(mode(3840, 2400, 60));
    // Windows lists a mode once per colour depth, in no set order.
    display.modes = vec![
        mode(3840, 2400, 240),
        mode(3840, 2400, 60),
        mode(3840, 2400, 240),
        mode(3840, 2400, 60),
    ];
    let api = FakeDisplays::new(Some(vec![display]));

    assert_eq!(refresh_rates(&api).unwrap(), rates(&[60, 240]));
}

#[test]
fn no_internal_panel_is_an_error() {
    let api = FakeDisplays::new(Some(vec![monitor()]));

    assert!(matches!(
        refresh_rates(&api),
        Err(DisplayError::NoInternalPanel)
    ));
}

#[test]
fn two_internal_panels_are_no_panel() {
    // Which one is the laptop's is not known: nothing is set (ticket 282).
    let one = panel(mode(3840, 2400, 240));
    let mut two = panel(mode(1920, 1200, 60));
    two.name = r"\\.\DISPLAY9".to_string();
    let api = FakeDisplays::new(Some(vec![one, two]));

    assert!(matches!(
        refresh_rates(&api),
        Err(DisplayError::NoInternalPanel)
    ));
}

#[test]
fn no_rate_is_set_when_two_displays_count_as_the_panel() {
    let mut two = panel(mode(1920, 1200, 60));
    two.name = r"\\.\DISPLAY9".to_string();
    let mut api = FakeDisplays::new(Some(vec![panel(mode(3840, 2400, 240)), two]));

    let set = set_refresh_rate(&mut api, RefreshRate(60));

    assert!(matches!(set, Err(DisplayError::NoInternalPanel)), "{set:?}");
    assert_eq!(api.set, []);
}

#[test]
fn a_failed_query_is_an_error() {
    let api = FakeDisplays::new(None);

    assert!(matches!(refresh_rates(&api), Err(DisplayError::Query(_))));
}

#[test]
fn setting_a_rate_keeps_the_resolution() {
    let mut api = FakeDisplays::new(Some(vec![monitor(), panel(mode(3840, 2400, 240))]));

    set_refresh_rate(&mut api, RefreshRate(60)).unwrap();

    assert_eq!(
        api.set,
        vec![(
            r"\\.\DISPLAY1".into(),
            mode(3840, 2400, 60),
            ModeLife::Saved
        )]
    );
}

#[test]
fn an_unsupported_rate_is_an_error_and_sets_nothing() {
    // 440 Hz is offered only at 1920×1200, not at the current 4K.
    let mut api = FakeDisplays::new(Some(vec![panel(mode(3840, 2400, 240))]));

    let result = set_refresh_rate(&mut api, RefreshRate(440));

    assert!(matches!(
        result,
        Err(DisplayError::Unsupported(RefreshRate(440)))
    ));
    assert_eq!(api.set, []);
}

#[test]
fn setting_a_rate_without_the_panel_is_an_error() {
    let mut api = FakeDisplays::new(Some(vec![monitor()]));

    assert!(matches!(
        set_refresh_rate(&mut api, RefreshRate(60)),
        Err(DisplayError::NoInternalPanel)
    ));
    assert_eq!(api.set, []);
}

#[test]
fn the_panel_is_inactive_only_when_no_display_counts_as_it() {
    let mut two = panel(mode(1920, 1200, 60));
    two.name = r"\\.\DISPLAY9".to_string();

    assert!(panel_inactive(&FakeDisplays::new(Some(vec![monitor()]))));
    assert!(panel_inactive(&FakeDisplays::new(Some(vec![]))));
    let only_panel = FakeDisplays::new(Some(vec![panel(mode(3840, 2400, 240))]));
    assert!(!panel_inactive(&only_panel));
    let two_panels = FakeDisplays::new(Some(vec![panel(mode(3840, 2400, 240)), two]));
    assert!(!panel_inactive(&two_panels));
    assert!(!panel_inactive(&FakeDisplays::new(None)));
}
