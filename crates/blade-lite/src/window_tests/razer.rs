//! Razer's own software found at start or after a resume: a warning, and
//! nothing sent for it.

use std::time::Duration;

use blade_core::{Config, Preset, RESUME_PAUSE};
use i_slint_backend_testing::AccessibleRole::Button;
use platform::PowerEvent;
use razer_device::CONTROLLER_CLOSED;
use razer_proto::{BLADE_18, NativeMode, PerfMode};
use slint::{ComponentHandle, Model};

use super::{
    FAKE_ON_BATTERY, FAKE_RELEASED, FAKE_REOPENED, Fixture, click, fixture, fixture_on,
    fixture_with_programs, log_path,
};
use crate::Choice;
use crate::fakes::STEP_DOWN;
use crate::shell::{Reopened, note_open};

const SYNAPSE: &str = "Razer Synapse Service";
const UPDATER: &str = "RazerFirmwareUpdater.exe";

/// Looks, then fills the windows, as the app does at start.
fn look(f: &Fixture) -> bool {
    let first = f.shell.look_for_razer();
    f.shell.refresh(None);
    first
}

#[test]
fn razer_software_shows_a_warning_and_sends_nothing() {
    let f = fixture(Config::default());
    f.shell.programs().set(&["explorer.exe", SYNAPSE]);
    let before = f.shell.app().machine().controller.inner.sent.len();

    let first = look(&f);

    assert!(first, "the first find opens the window");
    assert_eq!(f.shell.app().machine().controller.inner.sent.len(), before);
    let error = f.shell.window().get_error();
    assert!(error.contains(SYNAPSE), "{error}");
    assert!(!error.contains("explorer"), "{error}");
    let log = std::fs::read_to_string(log_path()).unwrap();
    assert!(log.contains(SYNAPSE), "{log}");
}

#[test]
fn the_window_opens_for_razer_software_only_once() {
    let f = fixture(Config::default());
    f.shell.programs().set(&[SYNAPSE]);
    assert!(look(&f));

    assert!(!look(&f));
    assert!(f.shell.window().get_error().contains(SYNAPSE));
}

#[test]
fn the_warning_goes_once_razer_software_is_gone() {
    let f = fixture(Config::default());
    f.shell.programs().set(&[SYNAPSE]);
    look(&f);

    f.shell.programs().set(&[]);
    assert!(!look(&f));

    assert_eq!(f.shell.window().get_error(), "");
}

#[test]
fn razer_software_is_looked_for_after_a_resume() {
    let f = fixture(Config::default());
    f.shell.programs().set(&[SYNAPSE]);
    let (sender, receiver) = std::sync::mpsc::channel();
    sender.send(PowerEvent::Resumed).unwrap();

    f.shell.follow_power(&receiver);
    i_slint_backend_testing::mock_elapsed_time(RESUME_PAUSE + Duration::from_millis(1));

    assert!(f.shell.window().get_error().contains(SYNAPSE));
}

/// Opens the controller again, as a failed send would, and ticks once.
/// Returns what was sent then.
fn reopen(f: &Fixture, asked: Reopened) -> usize {
    f.shell.window().hide().unwrap();
    FAKE_RELEASED.set(false);
    let before = f.shell.app().machine().controller.inner.sent.len();
    FAKE_REOPENED.set(asked);
    f.shell.tick();
    f.shell.app().machine().controller.inner.sent.len() - before
}

fn pause_ends() {
    i_slint_backend_testing::mock_elapsed_time(RESUME_PAUSE + Duration::from_millis(1));
}

#[test]
fn after_the_controller_is_opened_again_razer_software_shows_and_the_window_opens() {
    let f = fixture(Config::default());
    f.shell.programs().set(&[SYNAPSE]);
    f.shell.tick();
    assert_eq!(
        f.shell.window().get_error(),
        "",
        "no look without a new open"
    );

    assert_eq!(
        reopen(&f, Reopened::Opened),
        0,
        "nothing is sent in the pause"
    );
    assert!(!FAKE_RELEASED.get(), "held in the pause");
    pause_ends();

    assert!(FAKE_RELEASED.get());
    assert!(f.shell.window().get_error().contains(SYNAPSE));
    assert!(f.shell.window().window().is_visible());
    assert_eq!(FAKE_REOPENED.get(), Reopened::No, "the flag is taken");
}

#[test]
fn after_the_controller_is_opened_again_the_settings_are_sent_again() {
    let f = fixture(Config::default());
    let before = f.shell.app().machine().controller.inner.sent.len();

    assert_eq!(reopen(&f, Reopened::Opened), 0);
    pause_ends();

    assert!(f.shell.app().machine().controller.inner.sent.len() > before);
    assert_eq!(f.shell.window().get_error(), "");
    assert!(!f.shell.window().window().is_visible());
}

#[test]
fn a_click_before_the_tick_after_an_open_again_sends_nothing() {
    let f = fixture(Config::default());
    let before = f.shell.app().machine().controller.inner.sent.len();
    FAKE_REOPENED.set(Reopened::Opened);

    click(&f.shell.window(), Button, "Silent");

    assert_eq!(f.shell.app().machine().controller.inner.sent.len(), before);
    pause_ends();
}

#[test]
fn a_charger_pulled_in_the_pause_after_an_open_again_sends_no_ac_preset() {
    let f = fixture_on(
        &STEP_DOWN,
        Config {
            preset: Preset::Performance,
            ..Config::default()
        },
    );
    let (sender, receiver) = std::sync::mpsc::channel();
    f.shell.listen_for_power(receiver);
    let before = f.shell.app().machine().controller.inner.sent.len();

    reopen(&f, Reopened::Opened);
    FAKE_ON_BATTERY.set(true);
    sender.send(PowerEvent::OnBattery).unwrap();
    f.shell.tick();
    pause_ends();

    let app = f.shell.app();
    let sent = &app.machine().controller.inner.sent[before..];
    let performance = PerfMode::Performance.commands(&BLADE_18).unwrap();
    assert!(
        !sent.iter().any(|command| performance.contains(command)),
        "{sent:?}"
    );
    assert!(app.on_battery());
    // Once, with the start: not also before it (ticket 256).
    let balanced = PerfMode::Balanced.commands(&BLADE_18).unwrap();
    let balanced_sends = sent
        .windows(balanced.len())
        .filter(|run| *run == balanced)
        .count();
    assert_eq!(balanced_sends, 1, "{sent:?}");
}

#[test]
fn a_failed_open_again_only_looks_for_razer_software() {
    let f = fixture(Config::default());
    f.shell.programs().set(&[SYNAPSE]);

    assert_eq!(reopen(&f, Reopened::Failed), 0);

    assert!(f.shell.window().window().is_visible());
    assert!(!FAKE_RELEASED.get(), "no handle to release");
    // No pause: a click goes on at once.
    let before = f.shell.app().machine().controller.inner.sent.len();
    click(&f.shell.window(), Button, "Silent");
    assert!(f.shell.app().machine().controller.inner.sent.len() > before);
}

#[test]
fn opens_again_are_logged_once_per_run_and_each_new_failure_once() {
    // Texts no other test uses, as the log is shared.
    let gone = std::io::Error::other("ReopenLogTest gone");
    let taken = std::io::Error::other("ReopenLogTest taken");
    let lines = |text: &str| {
        let log = std::fs::read_to_string(log_path()).unwrap();
        log.lines().filter(|line| line.contains(text)).count()
    };
    let mut said = blade_lite::ShownErrors::default();
    let opened_before = lines("the controller was opened again");

    assert_eq!(note_open(&mut said, true, Some(&gone)), Reopened::Failed);
    assert_eq!(note_open(&mut said, true, Some(&gone)), Reopened::No);
    assert_eq!(note_open(&mut said, true, Some(&taken)), Reopened::Failed);
    assert_eq!(note_open(&mut said, true, None), Reopened::Opened);
    // That handle died before any reply was read: the same run, not logged.
    assert_eq!(note_open(&mut said, false, None), Reopened::Opened);
    assert_eq!(note_open(&mut said, false, Some(&gone)), Reopened::Failed);

    assert_eq!(lines("ReopenLogTest gone"), 2);
    assert_eq!(lines("ReopenLogTest taken"), 1);
    // Other tests may log it too, at the same time.
    assert!(lines("the controller was opened again") > opened_before);
}

#[test]
fn an_unlisted_firmware_shows_a_warning_beside_the_razer_one() {
    let f = fixture(Config::default());
    f.shell.programs().set(&[SYNAPSE]);
    f.shell.app().machine_mut().controller.inner.firmware = Some(vec![1, 9]);
    f.shell.app().check_firmware();

    look(&f);

    let error = f.shell.window().get_error();
    assert!(error.contains(SYNAPSE), "{error}");
    assert!(error.contains("firmware is 1.9"), "{error}");
}

#[test]
fn a_click_sends_nothing_while_a_razer_updater_runs() {
    let f = fixture(Config::default());
    f.shell.programs().set(&[UPDATER]);
    look(&f);
    let before = f.shell.app().machine().controller.inner.sent.len();

    click(&f.shell.window(), Button, "Performance");

    assert_eq!(f.shell.app().machine().controller.inner.sent.len(), before);
    let error = f.shell.window().get_error();
    assert!(error.contains("updater"), "{error}");
}

#[test]
fn a_click_looks_for_a_razer_updater_first() {
    let f = fixture(Config::default());
    f.shell.programs().set(&[UPDATER]);
    let before = f.shell.app().machine().controller.inner.sent.len();

    click(&f.shell.window(), Button, "Silent");

    assert_eq!(f.shell.app().machine().controller.inner.sent.len(), before);
    let error = f.shell.window().get_error();
    assert!(error.contains("updater"), "{error}");
}

/// How many Balanced preset runs were sent since `before` commands.
fn balanced_runs_since(f: &Fixture, before: usize) -> usize {
    let balanced = PerfMode::Balanced.commands(&BLADE_18).unwrap();
    let sent = f.shell.app().machine().controller.inner.sent[before..].to_vec();
    sent.windows(balanced.len())
        .filter(|run| *run == balanced.as_slice())
        .count()
}

#[test]
fn the_settings_go_again_after_a_pause_when_a_razer_updater_ends() {
    let f = fixture(Config::default());
    f.shell.programs().set(&[UPDATER]);
    look(&f);
    f.shell.programs().set(&[]);
    look(&f);
    let before = f.shell.app().machine().controller.inner.sent.len();

    f.shell.tick();
    assert_eq!(
        f.shell.app().machine().controller.inner.sent.len(),
        before,
        "not at once"
    );
    pause_ends();

    assert_eq!(balanced_runs_since(&f, before), 1);
}

#[test]
fn a_charger_pulled_while_an_updater_runs_sends_the_battery_preset_once_at_its_end() {
    let f = fixture_on(
        &STEP_DOWN,
        Config {
            preset: Preset::Performance,
            sixty_hz_on_battery: true,
            ..Config::default()
        },
    );
    f.shell.programs().set(&[UPDATER]);
    look(&f);
    FAKE_ON_BATTERY.set(true);
    f.shell.programs().set(&[]);
    look(&f);
    let before = f.shell.app().machine().controller.inner.sent.len();

    f.shell.tick();
    pause_ends();

    // Once, with the start (ticket 256), and the rate follows the pull.
    assert_eq!(balanced_runs_since(&f, before), 1);
    assert_eq!(f.shell.app().machine().displays.0.current.hz, 60);
}

#[test]
fn an_updater_that_ends_at_a_wake_gets_the_wake_send_only() {
    let f = fixture(Config::default());
    f.shell.programs().set(&[UPDATER]);
    look(&f);
    f.shell.programs().set(&[]);
    let before = f.shell.app().machine().controller.inner.sent.len();
    let (sender, receiver) = std::sync::mpsc::channel();
    sender.send(PowerEvent::Resumed).unwrap();

    f.shell.follow_power(&receiver);
    pause_ends();
    f.shell.tick();
    pause_ends();

    assert_eq!(balanced_runs_since(&f, before), 1);
}

#[test]
fn the_firmware_is_read_again_when_a_razer_updater_ends() {
    let f = fixture(Config::default());
    f.shell.programs().set(&[UPDATER]);
    look(&f);
    f.shell.app().machine_mut().controller.inner.firmware = Some(vec![1, 9]);
    f.shell.programs().set(&[]);
    look(&f);

    f.shell.tick();
    pause_ends();

    let error = f.shell.window().get_error();
    assert!(error.contains("firmware is 1.9"), "{error}");
}

#[test]
fn razer_software_started_later_is_found_within_a_minute() {
    let f = fixture(Config::default());
    f.shell.programs().set(&[SYNAPSE]);
    let now = std::time::Instant::now();

    f.shell.tick_at(now, std::time::SystemTime::now());
    f.shell
        .tick_at(now + Duration::from_secs(61), std::time::SystemTime::now());

    let error = f.shell.window().get_error();
    assert!(error.contains(SYNAPSE), "{error}");
}

#[test]
fn the_fan_guard_sends_nothing_while_razer_software_runs() {
    let mut config = Config {
        preset: Preset::Custom,
        ..Config::default()
    };
    config.custom.fan_rpm = Some(1600);
    let f = fixture(config);
    f.shell.programs().set(&[SYNAPSE]);
    look(&f);
    let before = f.shell.app().machine().controller.inner.sent.len();
    let start = std::time::Instant::now();
    let hot_end = 1;

    for second in 0..=hot_end {
        f.shell
            .watch_heat(None, Some(90), start + Duration::from_secs(second));
    }
    assert_eq!(f.shell.app().machine().controller.inner.sent.len(), before);

    // Once it is gone, the next reading sends the top speed.
    f.shell.programs().set(&[]);
    look(&f);
    f.shell
        .watch_heat(None, Some(90), start + Duration::from_secs(hot_end + 1));
    assert!(f.shell.app().machine().controller.inner.sent.len() > before);
}

fn manual_custom() -> Config {
    let mut config = Config {
        preset: Preset::Custom,
        ..Config::default()
    };
    config.custom.fan_rpm = Some(1600);
    config
}

/// The fan bytes of the mode writes sent since `before` commands: 0 is
/// auto (ticket 288).
fn fan_bytes_since(f: &Fixture, before: usize) -> Vec<u8> {
    let app = f.shell.app();
    let sent = &app.machine().controller.inner.sent[before..];
    sent.iter()
        .filter(|c| c.id == 0x0D02)
        .map(|c| c.args[3])
        .collect()
}

/// Whether `bytes` holds mode writes, all with the fans on auto.
fn all_auto(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.iter().all(|&byte| byte == 0)
}

#[test]
fn with_razer_software_at_start_a_saved_manual_fan_goes_on_auto() {
    let f = fixture_with_programs(manual_custom(), &[SYNAPSE]);

    let bytes = fan_bytes_since(&f, 0);
    assert!(all_auto(&bytes), "{bytes:?}");
}

#[test]
fn razer_software_found_later_puts_a_manual_fan_on_auto_until_it_ends() {
    let f = fixture(manual_custom());
    let before = sent_count(&f);

    f.shell.programs().set(&[SYNAPSE]);
    look(&f);
    assert_eq!(sent_count(&f), before, "only noted: a poll sends it");
    let now = polls(&f, std::time::Instant::now());
    let bytes = fan_bytes_since(&f, before);
    assert!(all_auto(&bytes), "{bytes:?}");

    let gone = sent_count(&f);
    f.shell.programs().set(&[]);
    look(&f);
    polls(&f, now);
    let bytes = fan_bytes_since(&f, gone);
    assert!(!bytes.is_empty(), "the manual fan again");
    assert!(bytes.iter().all(|&byte| byte != 0), "{bytes:?}");
}

fn sent_count(f: &Fixture) -> usize {
    f.shell.app().machine().controller.inner.sent.len()
}

/// Ticks a second apart for 10 s from `from`, with no new look (the last
/// was just now); returns the time after them.
fn polls(f: &Fixture, from: std::time::Instant) -> std::time::Instant {
    let mut now = from;
    f.shell.tick_at(now, std::time::SystemTime::now());
    for _ in 0..10 {
        now += Duration::from_secs(1);
        f.shell.tick_at(now, std::time::SystemTime::now());
    }
    now
}

#[test]
fn a_failed_send_of_the_fans_on_auto_goes_again_while_razer_software_runs() {
    let f = fixture(manual_custom());
    f.shell.programs().set(&[SYNAPSE]);
    look(&f);
    f.shell.app().machine_mut().controller.inner.fails = true;
    let now = polls(&f, std::time::Instant::now());
    f.shell.app().machine_mut().controller.inner.fails = false;
    let before = sent_count(&f);

    polls(&f, now);

    let bytes = fan_bytes_since(&f, before);
    assert!(all_auto(&bytes), "{bytes:?}");
    assert!(!f.shell.app().preset_unsure());
}

#[test]
fn razer_software_gone_at_a_wake_with_the_charger_pulled_sends_no_manual_fan() {
    let f = fixture_with_programs(manual_custom(), &[SYNAPSE]);
    super::sleep::power(&f, &[PowerEvent::Suspending]);
    f.shell.programs().set(&[]);
    FAKE_ON_BATTERY.set(true);
    let before = sent_count(&f);

    super::sleep::power(&f, &[PowerEvent::Resumed]);
    super::sleep::pause_ends();

    let bytes = fan_bytes_since(&f, before);
    assert!(all_auto(&bytes), "{bytes:?}");
}

#[test]
fn a_click_that_finds_razer_software_gone_sends_only_its_own_preset() {
    let f = fixture_with_programs(manual_custom(), &[SYNAPSE]);
    f.shell.programs().set(&[]);
    let before = sent_count(&f);

    click(&f.shell.window(), Button, "Balanced");

    let bytes = fan_bytes_since(&f, before);
    assert!(all_auto(&bytes), "{bytes:?}");
    let balanced = PerfMode::Balanced.commands(&BLADE_18).unwrap();
    let modes = balanced.iter().filter(|c| c.id == 0x0D02).count();
    assert_eq!(bytes.len(), modes, "only the click's own preset");
}

#[test]
fn a_quit_while_razer_software_runs_sends_no_manual_fan() {
    let f = fixture_with_programs(manual_custom(), &[SYNAPSE]);
    let before = sent_count(&f);

    f.shell.quit();

    let bytes = fan_bytes_since(&f, before);
    assert!(all_auto(&bytes), "{bytes:?}");
    let app = f.shell.app();
    let sent = &app.machine().controller.inner.sent;
    assert!(sent.ends_with(&PerfMode::Balanced.commands(&BLADE_18).unwrap()));
}

#[test]
fn a_fan_click_while_razer_software_runs_sends_the_fans_on_auto_and_saves_it() {
    let f = fixture_with_programs(manual_custom(), &[SYNAPSE]);
    let before = f.shell.app().machine().controller.inner.sent.len();

    f.shell
        .act(|app| app.on_performance(ui::PerformanceCommand::SetFanRpm(Some(3000))));

    let bytes = fan_bytes_since(&f, before);
    assert!(all_auto(&bytes), "{bytes:?}");
    assert_eq!(f.shell.app().config().custom.fan_rpm, Some(3000));
}

#[test]
fn razer_software_found_in_a_pause_sends_nothing_at_once() {
    let f = fixture(manual_custom());
    super::sleep::power(&f, &[PowerEvent::Suspending]);
    let before = f.shell.app().machine().controller.inner.sent.len();

    f.shell.programs().set(&[SYNAPSE]);
    look(&f);

    assert_eq!(fan_bytes_since(&f, before), []);
}

#[test]
fn the_warning_says_a_manual_fan_runs_on_auto() {
    let f = fixture_with_programs(manual_custom(), &[SYNAPSE]);

    let error = f.shell.window().get_error();
    assert!(error.contains("fans on auto"), "{error}");
}

#[test]
fn the_fan_guard_sends_nothing_while_a_razer_updater_runs() {
    let mut config = Config {
        preset: Preset::Custom,
        ..Config::default()
    };
    config.custom.fan_rpm = Some(1600);
    let f = fixture(config);
    f.shell.programs().set(&[UPDATER]);
    look(&f);
    let before = f.shell.app().machine().controller.inner.sent.len();
    let start = std::time::Instant::now();
    let hot_end = 1;

    for second in 0..=hot_end {
        f.shell
            .watch_heat(None, Some(90), start + Duration::from_secs(second));
    }
    assert_eq!(f.shell.app().machine().controller.inner.sent.len(), before);

    // Once it is gone, the next reading sends the top speed.
    f.shell.programs().set(&[]);
    look(&f);
    f.shell
        .watch_heat(None, Some(90), start + Duration::from_secs(hot_end + 1));
    assert!(f.shell.app().machine().controller.inner.sent.len() > before);
}

/// The label chosen in `choices`.
fn chosen(choices: &slint::ModelRc<Choice>) -> String {
    let chosen = choices.iter().find(|choice| choice.selected);
    chosen.expect("one is chosen").label.into()
}

fn native_reads_since(f: &Fixture, before: usize) -> usize {
    let app = f.shell.app();
    let asked = &app.machine().controller.inner.asked[before..];
    asked.iter().filter(|&c| *c == NativeMode::query()).count()
}

#[test]
fn a_window_fill_reads_no_native_mode_while_razer_software_runs() {
    let f = fixture(Config::default());
    f.shell.programs().set(&[SYNAPSE]);
    let before = f.shell.app().machine().controller.inner.asked.len();

    look(&f);

    assert_eq!(native_reads_since(&f, before), 0);
}

#[test]
fn while_razer_software_runs_a_fill_shows_the_rate_and_the_native_mode_last_read() {
    let f = fixture(Config::default());
    f.shell.programs().set(&[SYNAPSE]);
    look(&f);
    f.shell.app().machine_mut().displays.0.current.hz = 120;

    f.shell.refresh(None);

    assert_eq!(chosen(&f.shell.window().get_rates()), "120 Hz");
    assert_eq!(chosen(&f.shell.flyout().get_rates()), "120 Hz");
    let natives = f.shell.window().get_native_modes();
    assert_eq!(chosen(&natives), "3840 × 2400, up to 240 Hz");
}

#[test]
fn with_razer_software_at_start_the_rates_show_and_no_native_mode_is_chosen() {
    let f = fixture_with_programs(Config::default(), &[SYNAPSE]);

    assert_eq!(native_reads_since(&f, 0), 0);
    assert_eq!(chosen(&f.shell.window().get_rates()), "240 Hz");
    assert_eq!(chosen(&f.shell.flyout().get_rates()), "240 Hz");
    let natives = f.shell.window().get_native_modes();
    assert!(natives.row_count() > 0);
    assert!(natives.iter().all(|choice| !choice.selected));
    assert_eq!(f.shell.window().get_native_note(), "Unknown");
}

#[test]
fn while_razer_software_runs_a_rate_click_sets_the_rate_and_reads_no_native_mode() {
    let f = fixture_with_programs(Config::default(), &[SYNAPSE]);

    click(&f.shell.window(), Button, "120 Hz");

    assert_eq!(native_reads_since(&f, 0), 0);
    assert_eq!(f.shell.app().machine().displays.0.current.hz, 120);
    assert_eq!(chosen(&f.shell.window().get_rates()), "120 Hz");
}

#[test]
fn while_razer_software_runs_a_refused_60_hz_tried_again_shows_with_no_native_mode_read() {
    let f = fixture_with_programs(
        Config {
            sixty_hz_on_battery: true,
            ..Config::default()
        },
        &[SYNAPSE],
    );
    FAKE_ON_BATTERY.set(true);
    f.shell.app().machine_mut().displays.1 = 1;
    let (sender, receiver) = std::sync::mpsc::channel();
    f.shell.listen_for_power(receiver);
    sender.send(PowerEvent::OnBattery).unwrap();

    for _ in 0..3 {
        f.shell.tick();
    }

    assert_eq!(f.shell.app().machine().displays.0.current.hz, 60);
    assert_eq!(chosen(&f.shell.window().get_rates()), "60 Hz");
    assert_eq!(native_reads_since(&f, 0), 0);
}

#[test]
fn while_razer_software_runs_a_native_mode_click_shows_the_new_mode() {
    let f = fixture(Config::default());
    f.shell.programs().set(&[SYNAPSE]);
    look(&f);

    click(&f.shell.window(), Button, "1920 × 1200, up to 440 Hz");

    let natives = f.shell.window().get_native_modes();
    assert_eq!(chosen(&natives), "1920 × 1200, up to 440 Hz");
}

#[test]
fn a_failed_look_shows_no_warning() {
    let f = fixture(Config::default());
    f.shell.programs().fail();

    assert!(!look(&f));

    assert_eq!(f.shell.window().get_error(), "");
}

#[test]
fn a_failed_look_keeps_the_warning() {
    let f = fixture(Config::default());
    f.shell.programs().set(&[SYNAPSE]);
    look(&f);

    f.shell.programs().fail();
    assert!(!look(&f));

    assert!(f.shell.window().get_error().contains(SYNAPSE));
}

#[test]
fn the_warning_is_logged_when_it_comes_and_goes() {
    // A name no other test uses, as the log is shared.
    const ONLY_HERE: &str = "RazerLogTest.exe";
    let lines = |text: &str| {
        let log = std::fs::read_to_string(log_path()).unwrap();
        log.lines().filter(|line| line.contains(text)).count()
    };
    let f = fixture(Config::default());
    f.shell.programs().set(&[ONLY_HERE]);
    let gone_before = lines("Razer software no longer runs");

    look(&f);
    look(&f);
    f.shell.programs().set(&[]);
    look(&f);

    assert_eq!(lines(ONLY_HERE), 1);
    // Other tests may log it too, at the same time.
    assert!(lines("Razer software no longer runs") > gone_before);
}

#[test]
fn the_firmware_is_read_again_after_the_controller_is_opened_again() {
    let f = fixture(Config::default());
    f.shell.app().machine_mut().controller.inner.firmware = Some(vec![1, 9]);

    reopen(&f, Reopened::Opened);
    pause_ends();

    let error = f.shell.window().get_error();
    assert!(error.contains("firmware is 1.9"), "{error}");
}

#[test]
fn a_firmware_read_that_failed_is_tried_again_each_minute() {
    let f = fixture(Config::default());
    let good = f.shell.app().machine().controller.inner.firmware.clone();
    f.shell.app().machine_mut().controller.inner.firmware = None;
    f.shell.app().check_firmware();
    f.shell.refresh(None);
    assert!(f.shell.window().get_error().contains("could not be read"));
    f.shell.app().machine_mut().controller.inner.firmware = good;
    let now = std::time::Instant::now();

    f.shell.tick_at(now, std::time::SystemTime::now());
    f.shell
        .tick_at(now + Duration::from_secs(61), std::time::SystemTime::now());

    let error = f.shell.window().get_error();
    assert!(!error.contains("firmware"), "{error}");
}

#[test]
fn read_failures_while_the_controller_is_gone_are_said_once() {
    let f = fixture(Config::default());
    let gone = |read: &str| {
        format!("{read}: the controller call failed: the HID layer failed: {CONTROLLER_CLOSED}")
    };
    let log_lines = || {
        std::fs::read_to_string(log_path())
            .unwrap()
            .lines()
            .filter(|line| line.contains(CONTROLLER_CLOSED))
            .count()
    };
    let before = log_lines();

    f.shell
        .say_read_errors(&[gone("CPU temperature"), gone("fans")]);
    f.shell
        .say_read_errors(&[gone("charger"), "GPU: driver error".to_owned()]);

    assert_eq!(log_lines() - before, 1);
    let log = std::fs::read_to_string(log_path()).unwrap();
    assert!(log.contains("read failed: GPU: driver error"), "{log}");
    assert!(log.contains("(more such reads are not logged until it is opened again)"));

    // A handle that dies at each open again logs no line each time.
    for _ in 0..2 {
        reopen(&f, Reopened::Opened);
        pause_ends();
        f.shell.say_read_errors(&[gone("fans")]);
    }
    assert_eq!(log_lines() - before, 1);
}

#[test]
fn a_failed_look_is_said_once_per_quiet_time() {
    let f = fixture(Config::default());
    f.shell.programs().fail();

    look(&f);

    let error = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
    assert!(f.shell.said_lately(&format!(
        "running programs, to look for Razer software: {error}"
    )));
}

#[test]
fn a_failed_charge_limit_read_at_start_is_logged_at_the_fill() {
    let f = fixture(Config::default());
    f.shell.app().machine_mut().controller.inner.charge = None;

    f.shell.start().unwrap();
    f.shell.refresh(None);

    let error = razer_device::DeviceError::Busy;
    assert!(f.shell.said_lately(&format!("charge limit: {error}")));
}

/// The commands sent since `before` commands.
fn sent_since(f: &Fixture, before: usize) -> Vec<razer_proto::Command> {
    f.shell.app().machine().controller.inner.sent[before..].to_vec()
}

#[test]
fn while_razer_software_runs_a_weak_charger_on_a_tick_still_runs_balanced() {
    let f = fixture_on(
        &STEP_DOWN,
        Config {
            preset: Preset::Performance,
            ..Config::default()
        },
    );
    f.shell.programs().set(&[SYNAPSE]);
    look(&f);
    f.shell.app().machine_mut().controller.inner.charger = crate::fakes::FakeCharger::UsbC;
    let before = f.shell.app().machine().controller.inner.sent.len();

    // With no view open (ticket 258, user pick A).
    let start = std::time::Instant::now();
    f.shell.tick_at(start, std::time::SystemTime::now());
    f.shell.tick_at(
        start + blade_core::HEAT_INTERVAL,
        std::time::SystemTime::now(),
    );

    let balanced = PerfMode::Balanced.commands(&BLADE_18).unwrap();
    assert_eq!(sent_since(&f, before), balanced);
}

/// Performance runs on battery since ticket 307, so a failed one goes
/// again there while Synapse runs: it ends a Custom as well (ticket 258).
#[test]
fn while_razer_software_runs_a_failed_performance_on_battery_is_sent_again() {
    let f = fixture(Config {
        preset: Preset::Performance,
        ..Config::default()
    });
    f.shell.programs().set(&[SYNAPSE]);
    look(&f);
    FAKE_ON_BATTERY.set(true);
    super::sleep::power(&f, &[PowerEvent::OnBattery]);
    f.shell.app().machine_mut().controller.inner.fails = true;
    f.shell.act(|app| app.on_power(PowerEvent::Resumed));
    f.shell.app().machine_mut().controller.inner.fails = false;
    assert!(f.shell.app().preset_failures() > 0);
    let before = f.shell.app().machine().controller.inner.sent.len();

    let start = std::time::Instant::now();
    for second in [0, 10, 20, 30] {
        f.shell.tick_at(
            start + Duration::from_secs(second),
            std::time::SystemTime::now(),
        );
    }

    let performance = PerfMode::Performance.commands(&BLADE_18).unwrap();
    assert!(
        sent_since(&f, before).starts_with(&performance),
        "{:?}",
        sent_since(&f, before)
    );
}

#[test]
fn while_razer_software_runs_a_failed_battery_preset_is_sent_again() {
    let f = fixture_on(
        &STEP_DOWN,
        Config {
            preset: Preset::Performance,
            ..Config::default()
        },
    );
    f.shell.programs().set(&[SYNAPSE]);
    look(&f);
    f.shell.app().machine_mut().controller.inner.fails = true;
    FAKE_ON_BATTERY.set(true);
    super::sleep::power(&f, &[PowerEvent::OnBattery]);
    f.shell.app().machine_mut().controller.inner.fails = false;
    let before = f.shell.app().machine().controller.inner.sent.len();

    let start = std::time::Instant::now();
    for second in [0, 10, 20, 30] {
        f.shell.tick_at(
            start + Duration::from_secs(second),
            std::time::SystemTime::now(),
        );
    }

    let balanced = PerfMode::Balanced.commands(&BLADE_18).unwrap();
    assert!(
        sent_since(&f, before).starts_with(&balanced),
        "{:?}",
        sent_since(&f, before)
    );
}

/// `saved`, a Custom click whose send failed while Synapse runs on AC (the
/// controller may run Custom), then a weak charge: `saved` goes again, so
/// Custom can't stay on the weak charge (ticket 258). Performance too since
/// ticket 307: it runs there, and its send ends a Custom as well.
fn a_weak_charge_after_a_failed_custom_while_razer_runs_sends_again(saved: PerfMode) {
    let f = fixture(Config {
        preset: saved.into(),
        ..Config::default()
    });
    f.shell.programs().set(&[SYNAPSE]);
    look(&f);
    f.shell.app().machine_mut().controller.inner.fails = true;
    let clicked = f
        .shell
        .app()
        .on_performance(ui::PerformanceCommand::SetPreset(Preset::Custom));
    assert!(clicked.is_err());
    assert!(f.shell.app().preset_failures() > 0);
    f.shell.app().machine_mut().controller.inner.fails = false;
    let on_ac = f.shell.app().machine().controller.inner.sent.len();
    let start = std::time::Instant::now();
    let tick = |second| {
        f.shell.tick_at(
            start + Duration::from_secs(second),
            std::time::SystemTime::now(),
        );
    };
    // On AC nothing goes again, and the tries stay for the weak charge.
    [0, 10, 20, 30].into_iter().for_each(tick);
    assert!(
        !sent_since(&f, on_ac).iter().any(|c| c.id == 0x0D02),
        "{:?}",
        sent_since(&f, on_ac)
    );
    f.shell.app().machine_mut().controller.inner.charger = crate::fakes::FakeCharger::UsbC;
    let before = f.shell.app().machine().controller.inner.sent.len();

    [40, 50, 60, 70].into_iter().for_each(tick);

    let commands = saved.commands(&BLADE_18).unwrap();
    assert!(
        sent_since(&f, before).starts_with(&commands),
        "{:?}",
        sent_since(&f, before)
    );
}

#[test]
fn while_razer_software_runs_a_weak_charge_after_a_failed_custom_sends_silent_again() {
    a_weak_charge_after_a_failed_custom_while_razer_runs_sends_again(PerfMode::Silent);
}

#[test]
fn while_razer_software_runs_a_weak_charge_after_a_failed_custom_sends_performance_again() {
    a_weak_charge_after_a_failed_custom_while_razer_runs_sends_again(PerfMode::Performance);
}

#[test]
fn while_razer_software_runs_the_full_charger_back_sends_nothing() {
    let f = fixture_on(
        &STEP_DOWN,
        Config {
            preset: Preset::Performance,
            ..Config::default()
        },
    );
    f.shell.programs().set(&[SYNAPSE]);
    look(&f);
    f.shell.app().machine_mut().controller.inner.charger = crate::fakes::FakeCharger::UsbC;
    let start = std::time::Instant::now();
    f.shell.tick_at(start, std::time::SystemTime::now());
    f.shell.app().machine_mut().controller.inner.charger = crate::fakes::FakeCharger::Razer;
    let before = f.shell.app().machine().controller.inner.sent.len();

    for step in 1..=4 {
        f.shell.tick_at(
            start + blade_core::HEAT_INTERVAL * step,
            std::time::SystemTime::now(),
        );
    }

    // No step up with the fan guard off (ticket 258).
    assert_eq!(sent_since(&f, before), []);
    assert_eq!(f.shell.app().running_preset(), Preset::Balanced);
}
