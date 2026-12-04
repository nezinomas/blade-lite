//! Presets on battery, and the charge limit.

use blade_core::{Config, CustomSettings, Lighting, Preset};
use platform::{Display, OutputTechnology, PowerEvent};
use razer_proto::{BLADE_18, PerfMode};
use ui::{DisplayCommand, PerformanceCommand};

use crate::{
    LIMIT_OFF, LIMIT_ON, SET_CHARGE_LIMIT, WHITE, app, app_with, auto_fans_then, charge_limit,
    charge_limit_on, charger_steady, panel_hz, performance_app, sent, step_down_performance_app,
    step_down_with,
};

/// Sets a fan's target speed.
const SET_FAN: u16 = 0x0D01;
/// Sets a CPU or GPU boost.
const SET_BOOST: u16 = 0x0D07;
/// Sets the preset of one zone.
const SET_PRESET: u16 = 0x0D02;
/// The Custom mode byte in a preset set.
const CUSTOM_MODE: u8 = BLADE_18.custom.mode;

#[test]
fn on_battery_performance_runs_as_balanced_and_comes_back_on_ac() {
    let (mut app, _dir, _) = step_down_performance_app();

    app.on_power(PowerEvent::OnBattery).unwrap();
    assert_eq!(sent(&app), PerfMode::Balanced.commands(&BLADE_18).unwrap());
    assert_eq!(app.config().preset, Preset::Performance);

    app.on_power(PowerEvent::OnAc).unwrap();
    assert_eq!(sent(&app), PerfMode::Balanced.commands(&BLADE_18).unwrap());
    charger_steady(&mut app);
    let mut expected = PerfMode::Balanced.commands(&BLADE_18).unwrap();
    expected.extend(PerfMode::Performance.commands(&BLADE_18).unwrap());
    assert_eq!(sent(&app), expected);
}

#[test]
fn a_power_event_that_keeps_the_running_preset_sends_nothing() {
    let (mut app, _dir, _) = performance_app();

    app.on_power(PowerEvent::OnAc).unwrap();

    assert_eq!(sent(&app), []);
}

#[test]
fn performance_runs_on_battery() {
    let (mut app, _dir, path) = app();
    app.on_power(PowerEvent::OnBattery).unwrap();

    app.on_performance(PerformanceCommand::SetPreset(Preset::Performance))
        .unwrap();

    assert_eq!(
        sent(&app),
        PerfMode::Performance.commands(&BLADE_18).unwrap()
    );
    assert!(path.exists());
}

#[test]
fn on_battery_a_running_performance_stays() {
    let (mut app, _dir, _) = performance_app();

    app.on_power(PowerEvent::OnBattery).unwrap();

    assert_eq!(sent(&app), []);
}

#[test]
fn a_resume_on_battery_sends_a_saved_performance() {
    let (mut app, _dir, _) = performance_app();
    app.on_power(PowerEvent::OnBattery).unwrap();

    app.on_power(PowerEvent::Resumed).unwrap();

    assert_eq!(
        sent(&app),
        PerfMode::Performance.commands(&BLADE_18).unwrap()
    );
}

#[test]
fn custom_is_refused_on_battery() {
    let (mut app, _dir, path) = app();
    app.on_power(PowerEvent::OnBattery).unwrap();

    let result = app.on_performance(PerformanceCommand::SetPreset(Preset::Custom));

    assert!(result.is_err());
    assert_eq!(sent(&app), []);
    assert!(!path.exists());
}

#[test]
fn a_resume_on_battery_applies_balanced_for_a_saved_performance() {
    let (mut app, _dir, _) = step_down_performance_app();
    app.on_power(PowerEvent::OnBattery).unwrap();
    app.machine_mut().controller.inner.sent.clear();

    app.on_power(PowerEvent::Resumed).unwrap();

    assert_eq!(sent(&app), PerfMode::Balanced.commands(&BLADE_18).unwrap());
}

#[test]
fn start_reads_the_charge_limit_for_the_performance_view() {
    let (mut app, _dir, _) = app();
    app.machine_mut().controller.inner.charge = Some(LIMIT_ON);

    app.start().unwrap();

    assert_eq!(charge_limit_on(&app), Some(true));
}

#[test]
fn a_failed_charge_limit_read_hides_the_switch_and_keeps_the_start() {
    let (mut app, _dir, _) = app();

    app.start().unwrap();

    assert_eq!(charge_limit_on(&app), None);
    assert_ne!(sent(&app), []);
}

#[test]
fn a_resume_reads_the_charge_limit_again() {
    let (mut app, _dir, _) = app();
    app.machine_mut().controller.inner.charge = Some(LIMIT_ON);
    app.start().unwrap();
    app.machine_mut().controller.inner.charge = Some(LIMIT_OFF);

    app.on_power(PowerEvent::Resumed).unwrap();

    assert_eq!(charge_limit_on(&app), Some(false));
}

#[test]
fn the_charge_limit_switch_sends_its_command_and_saves_nothing() {
    let (mut app, _dir, path) = app();
    app.machine_mut().controller.inner.charge = Some(LIMIT_ON);
    app.start().unwrap();
    app.machine_mut().controller.inner.sent.clear();

    app.on_performance(PerformanceCommand::SetChargeLimit(false))
        .unwrap();

    assert_eq!(sent(&app), [charge_limit().command(false).unwrap()]);
    assert_eq!(charge_limit_on(&app), Some(false));
    assert!(!path.exists());
}

#[test]
fn a_failed_charge_limit_switch_shows_the_state_read_back() {
    let (mut app, _dir, _) = app();
    app.machine_mut().controller.inner.charge = Some(LIMIT_ON);
    app.start().unwrap();
    app.machine_mut().controller.inner.fails = true;

    assert!(
        app.on_performance(PerformanceCommand::SetChargeLimit(false))
            .is_err()
    );
    assert_eq!(charge_limit_on(&app), Some(true));
}

#[test]
fn a_charge_limit_that_does_not_take_shows_the_state_read_back() {
    let (mut app, _dir, _) = app();
    app.machine_mut().controller.inner.charge = Some(LIMIT_ON);
    app.machine_mut().controller.inner.charge_stuck = true;
    app.start().unwrap();

    assert!(
        app.on_performance(PerformanceCommand::SetChargeLimit(false))
            .is_err()
    );
    assert_eq!(charge_limit_on(&app), Some(true));
}

#[test]
fn a_charge_limit_switch_does_not_touch_the_preset() {
    let (mut app, _dir, _) = app();
    app.machine_mut().controller.inner.charge = Some(LIMIT_OFF);
    app.start().unwrap();
    let before = *app.config();
    app.machine_mut().controller.inner.sent.clear();

    app.on_performance(PerformanceCommand::SetChargeLimit(true))
        .unwrap();

    assert!(sent(&app).iter().all(|c| c.id == SET_CHARGE_LIMIT));
    assert_eq!(*app.config(), before);
}

#[test]
fn the_running_preset_is_the_one_the_power_source_lets_run() {
    let (mut app, _dir, _) = step_down_performance_app();
    assert_eq!(app.running_preset(), Preset::Performance);

    app.on_power(PowerEvent::OnBattery).unwrap();

    assert_eq!(app.running_preset(), Preset::Balanced);
}

#[test]
fn a_start_on_battery_sends_balanced_for_a_saved_custom_fan() {
    let (mut app, _dir, _) = app_with(Config {
        preset: Preset::Custom,
        custom: CustomSettings {
            fan_rpm: Some(1600),
            ..CustomSettings::default()
        },
        ..Config::default()
    });
    app.take_on_battery(Some(true));

    app.start().unwrap();

    let balanced = PerfMode::Balanced.commands(&BLADE_18).unwrap();
    assert!(
        sent(&app)
            .windows(balanced.len())
            .any(|run| run == balanced)
    );
    assert!(sent(&app).iter().all(|command| {
        command.id != SET_FAN
            && command.id != SET_BOOST
            && !(command.id == SET_PRESET
                && (command.args.get(2) == Some(&CUSTOM_MODE) || command.args.get(3) != Some(&0)))
    }));
    assert_eq!(app.config().preset, Preset::Custom);
}

#[test]
fn the_power_event_after_a_start_on_battery_sends_nothing() {
    let (mut app, _dir, _) = performance_app();
    app.take_on_battery(Some(true));
    app.start().unwrap();
    app.machine_mut().controller.inner.sent.clear();

    app.on_power(PowerEvent::OnBattery).unwrap();

    assert_eq!(sent(&app), []);
}

#[test]
fn an_ac_event_after_a_start_taken_as_battery_sends_the_saved_preset_once() {
    let (mut app, _dir, _) = step_down_performance_app();
    app.take_on_battery(Some(true));
    app.start().unwrap();
    app.machine_mut().controller.inner.sent.clear();

    app.on_power(PowerEvent::OnAc).unwrap();
    charger_steady(&mut app);

    assert_eq!(
        sent(&app),
        PerfMode::Performance.commands(&BLADE_18).unwrap()
    );
    assert_eq!(app.config().preset, Preset::Performance);
}

#[test]
fn a_resume_taken_as_battery_sends_balanced_for_a_saved_performance() {
    let (mut app, _dir, _) = step_down_performance_app();
    app.take_on_battery(Some(true));

    app.on_power(PowerEvent::Resumed).unwrap();

    let balanced = PerfMode::Balanced.commands(&BLADE_18).unwrap();
    assert!(
        sent(&app)
            .windows(balanced.len())
            .any(|run| run == balanced)
    );
    let performance = PerfMode::Performance.commands(&BLADE_18).unwrap();
    assert!(
        !sent(&app)
            .windows(performance.len())
            .any(|run| run == performance)
    );
}

#[test]
fn a_lighting_error_at_start_leaves_the_preset_sure() {
    let (mut app, _dir, _) = app_with(Config {
        lighting: Some(Lighting {
            brightness: 50,
            colour: WHITE,
            vapor_light: true,
        }),
        ..Config::default()
    });
    // The preset run goes, the lighting run fails.
    app.machine_mut().controller.inner.ok_runs = Some(1);

    assert!(app.start().is_err());
    app.machine_mut().controller.inner.ok_runs = None;
    app.machine_mut().controller.inner.sent.clear();

    assert!(!app.preset_unsure());
    assert!(!app.resend_preset().unwrap());
    assert_eq!(sent(&app), []);
}

#[test]
fn a_power_event_sends_again_after_a_failed_start() {
    let (mut app, _dir, _) = step_down_performance_app();
    app.take_on_battery(Some(true));
    app.machine_mut().controller.inner.fails = true;
    assert!(app.start().is_err());
    app.machine_mut().controller.inner.fails = false;
    app.machine_mut().controller.inner.sent.clear();

    app.on_power(PowerEvent::OnBattery).unwrap();

    // No send went whole yet and the preset is unsure, so a manual fan may
    // run: two steps (ticket 298).
    assert_eq!(sent(&app), auto_fans_then(PerfMode::Balanced));
}

/// After a whole start no manual fan may run, so a resend after a cut
/// switch goes alone, with no step (ticket 298).
#[test]
fn after_a_whole_start_the_resend_of_a_cut_switch_has_no_step() {
    let (mut app, _dir, _) = step_down_performance_app();
    app.take_on_battery(Some(false));
    app.start().unwrap();
    app.machine_mut().controller.inner.fails = true;
    assert!(app.on_power(PowerEvent::OnBattery).is_err());
    app.machine_mut().controller.inner.fails = false;
    app.machine_mut().controller.inner.sent.clear();

    assert!(app.resend_preset().unwrap());

    assert_eq!(sent(&app), PerfMode::Balanced.commands(&BLADE_18).unwrap());
}

#[test]
fn a_power_event_sends_again_after_a_failed_switch() {
    let (mut app, _dir, _) = step_down_performance_app();
    app.machine_mut().controller.inner.fails = true;
    assert!(app.on_power(PowerEvent::OnBattery).is_err());
    app.machine_mut().controller.inner.fails = false;

    app.on_power(PowerEvent::OnBattery).unwrap();

    // No send went whole yet and the preset is unsure, so a manual fan may
    // run: two steps (ticket 298).
    assert_eq!(sent(&app), auto_fans_then(PerfMode::Balanced));
}

#[test]
fn a_power_event_sends_again_after_a_failed_preset_click() {
    let (mut app, _dir, _) = app();
    app.machine_mut().controller.inner.fails = true;
    let click = app.on_performance(PerformanceCommand::SetPreset(Preset::Performance));
    assert!(click.is_err());
    app.machine_mut().controller.inner.fails = false;

    app.on_power(PowerEvent::OnBattery).unwrap();

    // No send went whole yet and the preset is unsure, so a manual fan may
    // run: two steps (ticket 298).
    assert_eq!(sent(&app), auto_fans_then(PerfMode::Balanced));
}

#[test]
fn the_rate_follows_the_battery_even_when_the_preset_send_fails() {
    let (mut app, _dir, _) = app_with(Config {
        sixty_hz_on_battery: true,
        ..Config::default()
    });
    app.machine_mut().controller.inner.fails = true;
    assert!(app.start().is_err());

    assert!(app.on_power(PowerEvent::OnBattery).is_err());

    assert_eq!(panel_hz(&app), 60);
}

#[test]
fn a_60_hz_refused_with_a_failed_preset_switch_is_tried_again() {
    let (mut app, _dir, _) = app_with(Config {
        sixty_hz_on_battery: true,
        ..Config::default()
    });
    let before = panel_hz(&app);
    app.machine_mut().controller.inner.fails = true;
    assert!(app.start().is_err());
    app.machine_mut().displays.1 = 1;

    // Only the preset error is shown.
    let switched = app.on_power(PowerEvent::OnBattery);
    assert!(
        matches!(switched, Err(blade_lite::AppError::Apply(_))),
        "{switched:?}"
    );
    assert_eq!(panel_hz(&app), before);
    assert!(app.battery_rate_pending());
    app.retry_battery_rate().unwrap();
    app.retry_battery_rate().unwrap();

    assert_eq!(panel_hz(&app), 60);
    assert!(!app.battery_rate_pending());
}

#[test]
fn a_switch_60_hz_the_panel_does_not_offer_is_shown_with_a_wake_s_tries_left() {
    let (mut app, _dir, _) = app_with(Config {
        sixty_hz_on_battery: true,
        ..Config::default()
    });
    // A wake on battery whose 60 Hz Windows refused.
    app.take_on_battery(Some(true));
    app.machine_mut().displays.1 = 1;
    app.on_power(PowerEvent::Resumed).unwrap();
    assert!(app.battery_rate_pending());
    app.machine_mut()
        .displays
        .0
        .modes
        .retain(|mode| mode.hz != 60);

    assert!(app.on_power(PowerEvent::OnBattery).is_err());
    // Trying again can't make the panel offer it, so it is not shown twice.
    assert!(!app.battery_rate_pending());
}

#[test]
fn a_60_hz_refused_at_a_switch_is_not_shown_while_tries_are_left() {
    let (mut app, _dir, _) = app_with(Config {
        sixty_hz_on_battery: true,
        ..Config::default()
    });
    app.machine_mut().displays.1 = 1;

    app.on_power(PowerEvent::OnBattery).unwrap();

    assert!(app.battery_rate_pending());
}

#[test]
fn a_60_hz_the_panel_does_not_offer_at_a_switch_is_shown() {
    let (mut app, _dir, _) = app_with(Config {
        sixty_hz_on_battery: true,
        ..Config::default()
    });
    app.machine_mut()
        .displays
        .0
        .modes
        .retain(|mode| mode.hz != 60);

    assert!(app.on_power(PowerEvent::OnBattery).is_err());
    assert!(!app.battery_rate_pending());
}

/// The app with 60 Hz on battery whose panel does not offer 60 Hz, after
/// a switch to battery whose preset send failed too.
fn no_60_hz_behind_a_failed_switch() -> (crate::fakes::TestApp, tempfile::TempDir) {
    failed_switch_with(|panel| panel.modes.retain(|mode| mode.hz != 60))
}

/// The app with 60 Hz on battery, its panel changed by `change`, after a
/// switch to battery whose preset send failed.
fn failed_switch_with(
    change: impl FnOnce(&mut Display),
) -> (crate::fakes::TestApp, tempfile::TempDir) {
    let (mut app, dir, _) = step_down_with(Config {
        preset: Preset::Performance,
        sixty_hz_on_battery: true,
        ..Config::default()
    });
    change(&mut app.machine_mut().displays.0);
    app.machine_mut().controller.inner.fails = true;
    let switched = app.on_power(PowerEvent::OnBattery);
    assert!(
        matches!(switched, Err(blade_lite::AppError::Apply(_))),
        "{switched:?}"
    );
    (app, dir)
}

#[test]
fn a_lasting_60_hz_error_behind_a_failed_preset_shows_once_a_resend_works() {
    let (mut app, _dir) = no_60_hz_behind_a_failed_switch();
    app.machine_mut().controller.inner.fails = false;

    let resent = app.resend_preset();

    assert!(
        matches!(resent, Err(blade_lite::AppError::Display(_))),
        "{resent:?}"
    );
    assert!(!app.preset_unsure());
    // No send went whole yet and the preset is unsure, so a manual fan may
    // run: two steps (ticket 298).
    assert_eq!(sent(&app), auto_fans_then(PerfMode::Balanced));
    // Shown once.
    assert!(!app.resend_preset().unwrap());
}

#[test]
fn a_lasting_60_hz_error_waits_out_a_failed_resend() {
    let (mut app, _dir) = no_60_hz_behind_a_failed_switch();
    let failed = app.resend_preset();
    assert!(
        matches!(failed, Err(blade_lite::AppError::Apply(_))),
        "{failed:?}"
    );
    app.machine_mut().controller.inner.fails = false;

    let resent = app.resend_preset();

    assert!(
        matches!(resent, Err(blade_lite::AppError::Display(_))),
        "{resent:?}"
    );
}

#[test]
fn a_new_power_event_drops_a_held_60_hz_error() {
    let (mut app, _dir) = no_60_hz_behind_a_failed_switch();
    app.on_power(PowerEvent::OnAc).unwrap_err();
    app.machine_mut().controller.inner.fails = false;

    assert!(app.resend_preset().unwrap());
}

#[test]
fn a_preset_click_that_works_drops_a_held_60_hz_error() {
    let (mut app, _dir) = no_60_hz_behind_a_failed_switch();
    app.machine_mut().controller.inner.fails = false;
    app.on_performance(PerformanceCommand::SetPreset(Preset::Silent))
        .unwrap();
    // A later failed click marks the preset unsure again.
    app.machine_mut().controller.inner.fails = true;
    assert!(
        app.on_performance(PerformanceCommand::SetPreset(Preset::Balanced))
            .is_err()
    );
    app.machine_mut().controller.inner.fails = false;

    assert!(app.resend_preset().unwrap());
}

#[test]
fn turning_the_60_hz_switch_off_drops_a_held_60_hz_error() {
    let (mut app, _dir) = no_60_hz_behind_a_failed_switch();
    app.on_display(DisplayCommand::SetSixtyHzOnBattery(false))
        .unwrap();
    app.machine_mut().controller.inner.fails = false;

    assert!(app.resend_preset().unwrap());
}

#[test]
fn a_last_failed_resend_drops_a_held_60_hz_error() {
    let (mut app, _dir) = no_60_hz_behind_a_failed_switch();
    for _ in 0..blade_lite::RESEND_TRIES {
        assert!(app.resend_preset().is_err());
    }
    // A later failed click gives the resends their tries again.
    assert!(
        app.on_performance(PerformanceCommand::SetPreset(Preset::Balanced))
            .is_err()
    );
    app.machine_mut().controller.inner.fails = false;

    assert!(app.resend_preset().unwrap());
}

#[test]
fn no_panel_behind_a_failed_switch_is_not_held() {
    // The window's display view shows it already.
    let (mut app, _dir) = failed_switch_with(|panel| panel.technology = OutputTechnology::External);
    app.machine_mut().controller.inner.fails = false;

    assert!(app.resend_preset().unwrap());
}

/// The app with 60 Hz on battery, on battery, the panel at 60 Hz. Returns
/// the rate from before battery.
fn on_battery_at_60_hz() -> (crate::fakes::TestApp, tempfile::TempDir, u32) {
    let (mut app, dir, _) = app_with(Config {
        sixty_hz_on_battery: true,
        ..Config::default()
    });
    let before = panel_hz(&app);
    app.on_power(PowerEvent::OnBattery).unwrap();
    assert_eq!(panel_hz(&app), 60);
    (app, dir, before)
}

#[test]
fn a_resume_on_ac_puts_the_rate_back() {
    // The charger went in during the sleep, before its power event.
    let (mut app, _dir, before) = on_battery_at_60_hz();
    app.take_on_battery(Some(false));

    app.on_power(PowerEvent::Resumed).unwrap();

    assert_eq!(panel_hz(&app), before);
}

#[test]
fn a_resume_on_a_new_battery_sets_60_hz() {
    // The charger was pulled in the sleep, before its power event.
    let (mut app, _dir, _) = app_with(Config {
        sixty_hz_on_battery: true,
        ..Config::default()
    });
    app.take_on_battery(Some(true));

    app.on_power(PowerEvent::Resumed).unwrap();

    assert_eq!(panel_hz(&app), 60);
}

#[test]
fn the_poll_sends_the_preset_again_after_a_failed_switch() {
    let (mut app, _dir, _) = step_down_performance_app();
    app.machine_mut().controller.inner.fails = true;
    assert!(app.on_power(PowerEvent::OnBattery).is_err());
    app.machine_mut().controller.inner.fails = false;

    assert!(app.resend_preset().unwrap());

    // No send went whole yet and the preset is unsure, so a manual fan may
    // run: two steps (ticket 298).
    assert_eq!(sent(&app), auto_fans_then(PerfMode::Balanced));
}

#[test]
fn the_poll_sends_nothing_once_the_preset_took() {
    let (mut app, _dir, _) = step_down_performance_app();
    app.machine_mut().controller.inner.fails = true;
    assert!(app.on_power(PowerEvent::OnBattery).is_err());
    app.machine_mut().controller.inner.fails = false;
    app.resend_preset().unwrap();
    app.machine_mut().controller.inner.sent.clear();

    assert!(!app.resend_preset().unwrap());

    assert_eq!(sent(&app), []);
}

#[test]
fn the_poll_sends_nothing_after_a_start_that_worked() {
    let (mut app, _dir, _) = performance_app();
    app.start().unwrap();
    app.machine_mut().controller.inner.sent.clear();

    assert!(!app.resend_preset().unwrap());

    assert_eq!(sent(&app), []);
}

#[test]
fn the_poll_tries_again_after_a_failed_resend() {
    let (mut app, _dir, _) = step_down_performance_app();
    app.machine_mut().controller.inner.fails = true;
    assert!(app.on_power(PowerEvent::OnBattery).is_err());

    assert!(app.resend_preset().is_err());
    app.machine_mut().controller.inner.fails = false;
    assert!(app.resend_preset().unwrap());

    // No send went whole yet and the preset is unsure, so a manual fan may
    // run: two steps (ticket 298).
    assert_eq!(sent(&app), auto_fans_then(PerfMode::Balanced));
}

#[test]
fn a_custom_send_cut_before_the_fan_is_sent_whole_on_the_next_poll() {
    let config = Config {
        preset: Preset::Custom,
        custom: CustomSettings {
            fan_rpm: Some(3000),
            ..CustomSettings::default()
        },
        ..Config::default()
    };
    let mut whole = crate::fakes::FakeController::default();
    blade_core::apply_performance(&config, &BLADE_18, &mut whole).unwrap();
    let fan_at = whole.sent.iter().position(|c| c.id == SET_FAN).unwrap();
    let (mut app, _dir, _) = app_with(config);
    app.take_on_battery(Some(true));
    app.start().unwrap();
    app.machine_mut().controller.inner.sent.clear();
    app.on_power(PowerEvent::OnAc).unwrap();
    let now = std::time::Instant::now();
    app.follow_charger_back(now).unwrap();
    // The mode write goes, the fan target does not.
    app.machine_mut().controller.inner.fails_after = Some(fan_at);
    assert!(
        app.follow_charger_back(now + blade_lite::CHARGER_STEADY)
            .is_err()
    );
    assert!(sent(&app).iter().all(|c| c.id != SET_FAN));
    app.machine_mut().controller.inner.fails_after = None;
    app.machine_mut().controller.inner.sent.clear();

    assert!(app.resend_preset().unwrap());

    assert_eq!(sent(&app), whole.sent);
}

#[test]
fn the_poll_sends_again_only_a_few_times() {
    let (mut app, _dir, _) = step_down_performance_app();
    app.machine_mut().controller.inner.fails = true;
    assert!(app.on_power(PowerEvent::OnBattery).is_err());
    for _ in 0..blade_lite::RESEND_TRIES {
        assert!(app.resend_preset().is_err());
    }
    app.machine_mut().controller.inner.fails = false;

    assert!(!app.resend_preset().unwrap());

    assert_eq!(sent(&app), []);
    assert!(app.preset_unsure());
}

#[test]
fn a_new_failure_gives_the_poll_its_tries_again() {
    let (mut app, _dir, _) = step_down_performance_app();
    app.machine_mut().controller.inner.fails = true;
    assert!(app.on_power(PowerEvent::OnBattery).is_err());
    for _ in 0..blade_lite::RESEND_TRIES {
        assert!(app.resend_preset().is_err());
    }
    assert!(app.on_power(PowerEvent::OnBattery).is_err());
    app.machine_mut().controller.inner.fails = false;

    assert!(app.resend_preset().unwrap());
}

#[test]
fn the_poll_after_a_failed_preset_click_sends_the_old_preset() {
    let (mut app, _dir, _) = app();
    app.machine_mut().controller.inner.fails = true;
    let click = app.on_performance(PerformanceCommand::SetPreset(Preset::Performance));
    assert!(click.is_err());
    app.machine_mut().controller.inner.fails = false;

    assert!(app.resend_preset().unwrap());

    // No send went whole yet and the preset is unsure, so a manual fan may
    // run: two steps (ticket 298).
    assert_eq!(sent(&app), auto_fans_then(PerfMode::Balanced));
    assert_eq!(app.config().preset, Preset::Balanced);
}

#[test]
fn a_resume_with_an_unknown_source_keeps_the_rate_on_ac() {
    let (mut app, _dir, _) = step_down_with(Config {
        preset: Preset::Performance,
        sixty_hz_on_battery: true,
        ..Config::default()
    });
    let before = panel_hz(&app);
    app.take_on_battery(None);

    app.on_power(PowerEvent::Resumed).unwrap();

    assert_eq!(panel_hz(&app), before);
    assert_eq!(app.running_preset(), Preset::Balanced);
}

#[test]
fn a_resume_on_ac_after_the_rate_was_put_back_sends_no_rate() {
    let (mut app, _dir, before) = on_battery_at_60_hz();
    app.on_power(PowerEvent::OnAc).unwrap();
    assert_eq!(panel_hz(&app), before);
    // Set outside the app: nothing is left to put back.
    app.machine_mut().displays.0.current.hz = 60;
    app.take_on_battery(Some(false));

    app.on_power(PowerEvent::Resumed).unwrap();

    assert_eq!(panel_hz(&app), 60);
}

#[test]
fn a_resume_with_an_unknown_source_pauses_the_60_hz_tries() {
    let (mut app, _dir, before) = on_battery_at_60_hz();
    // Windows puts the rate back in the wake, and refuses the next set.
    app.machine_mut().displays.0.current.hz = before;
    app.machine_mut().displays.1 = 1;
    app.take_on_battery(Some(true));
    app.on_power(PowerEvent::Resumed).unwrap();
    assert!(app.battery_rate_pending());
    app.take_on_battery(None);
    app.on_power(PowerEvent::Resumed).unwrap();

    assert!(!app.battery_rate_pending());
    app.retry_battery_rate().unwrap();

    assert_eq!(panel_hz(&app), before);
}

#[test]
fn a_known_read_that_matches_follows_the_rate_again_at_a_wake() {
    let (mut app, _dir, _) = app_with(Config {
        sixty_hz_on_battery: true,
        ..Config::default()
    });
    app.take_on_battery(None);
    app.source_read(true);

    app.on_power(PowerEvent::Resumed).unwrap();

    assert_eq!(panel_hz(&app), 60);
}

#[test]
fn a_value_refused_before_any_send_is_not_sent_again() {
    let (mut app, _dir, _) = app_with(Config {
        preset: Preset::Custom,
        ..Config::default()
    });

    assert!(
        app.on_performance(PerformanceCommand::SetCpuBoost(200))
            .is_err()
    );

    assert!(!app.resend_preset().unwrap());
    assert_eq!(sent(&app), []);
}

/// Ticket 275: on battery Balanced runs, so no Custom send checks the
/// value; it is refused before it is saved.
#[test]
fn a_custom_value_out_of_range_on_battery_is_refused_and_not_saved() {
    let (mut app, _dir, path) = app_with(Config {
        preset: Preset::Custom,
        ..Config::default()
    });
    app.on_power(PowerEvent::OnBattery).unwrap();
    let before = sent(&app).len();

    let result = app.on_performance(PerformanceCommand::SetCpuBoost(200));

    assert!(result.is_err());
    assert_eq!(sent(&app).len(), before);
    assert_eq!(app.config().custom, CustomSettings::default());
    assert!(!path.exists());
}

#[test]
fn a_refused_value_keeps_a_resend_still_due() {
    let (mut app, _dir, _) = app_with(Config {
        preset: Preset::Custom,
        ..Config::default()
    });
    app.machine_mut().controller.inner.fails = true;
    assert!(
        app.on_performance(PerformanceCommand::SetCpuBoost(1))
            .is_err()
    );
    app.machine_mut().controller.inner.fails = false;
    assert!(
        app.on_performance(PerformanceCommand::SetCpuBoost(200))
            .is_err()
    );

    assert!(app.preset_unsure());
    assert!(app.resend_preset().unwrap());
}

#[test]
fn a_start_with_a_bad_lighting_value_still_sends_the_preset_that_runs() {
    // Out of range, as a hand edit could leave it (ticket 261).
    let (mut app, _dir, _) = step_down_with(Config {
        preset: Preset::Performance,
        lighting: Some(Lighting {
            brightness: 200,
            colour: WHITE,
            vapor_light: true,
        }),
        ..Config::default()
    });
    app.take_on_battery(Some(true));

    let result = app.start();

    assert!(
        matches!(
            result,
            Err(blade_lite::AppError::Apply(
                blade_core::ApplyError::Brightness(_)
            ))
        ),
        "{result:?}"
    );
    assert_eq!(sent(&app), PerfMode::Balanced.commands(&BLADE_18).unwrap());
    assert!(!app.preset_unsure());
}

#[test]
fn a_wake_with_a_bad_lighting_value_still_sends_the_preset_that_runs() {
    let (mut app, _dir, _) = step_down_with(Config {
        preset: Preset::Performance,
        lighting: Some(Lighting {
            brightness: 200,
            colour: WHITE,
            vapor_light: true,
        }),
        ..Config::default()
    });
    app.take_on_battery(Some(true));

    let result = app.on_power(PowerEvent::Resumed);

    assert!(
        matches!(
            result,
            Err(blade_lite::AppError::Apply(
                blade_core::ApplyError::Brightness(_)
            ))
        ),
        "{result:?}"
    );

    assert_eq!(sent(&app), PerfMode::Balanced.commands(&BLADE_18).unwrap());
    assert!(!app.preset_unsure());
}

/// The app with 60 Hz on battery, on AC, then the source read unknown.
fn unknown_after_ac() -> (crate::fakes::TestApp, tempfile::TempDir) {
    let (mut app, dir, _) = app_with(Config {
        sixty_hz_on_battery: true,
        ..Config::default()
    });
    app.take_on_battery(None);
    (app, dir)
}

#[test]
fn a_known_battery_read_after_an_unknown_source_sets_60_hz_once() {
    let (mut app, _dir) = unknown_after_ac();

    assert!(app.source_read(true));
    app.rate_on_battery_read().unwrap();

    assert_eq!(panel_hz(&app), 60);
    assert!(!app.source_read(true), "known already");
}

#[test]
fn the_rate_at_a_battery_read_sends_nothing_while_the_source_is_unknown() {
    let (mut app, _dir) = unknown_after_ac();
    let before = panel_hz(&app);

    app.rate_on_battery_read().unwrap();

    assert_eq!(panel_hz(&app), before);
}

#[test]
fn the_rate_at_a_battery_read_sends_nothing_on_ac() {
    let (mut app, _dir) = unknown_after_ac();
    let before = panel_hz(&app);
    app.take_on_battery(Some(false));

    app.rate_on_battery_read().unwrap();

    assert_eq!(panel_hz(&app), before);
}

#[test]
fn the_rate_at_a_battery_read_keeps_a_rate_set_while_one_is_saved() {
    // On battery before: a rate set outside the app is kept (ticket 286).
    let (mut app, _dir, before) = on_battery_at_60_hz();
    app.take_on_battery(None);
    app.machine_mut().displays.0.current.hz = before;

    assert!(app.source_read(true));
    app.rate_on_battery_read().unwrap();

    assert_eq!(panel_hz(&app), before);
}

#[test]
fn the_rate_at_a_battery_read_leaves_a_panel_that_is_not_active() {
    let (mut app, _dir) = unknown_after_ac();
    app.machine_mut().displays.0.technology = OutputTechnology::External;
    app.source_read(true);

    assert!(app.rate_on_battery_read().is_ok());
}
