//! A long run over the fakes with mock time (ticket 147): many thousand
//! one-second ticks with random sleeps, charger swaps, opens again, failed
//! sends, clicks and heat. After each step the rules of ticket 146 hold
//! for what was sent, and the lists the shell keeps stay small. A usual
//! day's set commands are counted too, for the flash wear question.

use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant, SystemTime};

use blade_core::{Config, Lighting, Preset, RESUME_PAUSE};
use blade_lite::CHARGER_STEADY;
use i_slint_backend_testing::AccessibleRole::{self, Button, Switch};
use i_slint_backend_testing::ElementHandle;
use platform::PowerEvent;
use razer_proto::{BLADE_18, Charger, Command, Rgb};
use slint::platform::PointerEventButton;

use super::{
    FAKE_GPU, FAKE_MIC, FAKE_ON_BATTERY, FAKE_REOPENED, FAKE_SOURCE_UNKNOWN, FakeGpu, Fixture,
    fixture, flyout_selected_preset, selected_preset,
};
use crate::fakes::{FakeCharger, FakeController};
use crate::rules::{
    SET_BOOST, SET_FAN, SET_PRESET, VARIABLE_STORAGE, Zones, assert_battery_safe, assert_in_range,
    runs_on_battery,
};
use crate::shell::Reopened;

/// The set commands with a storage byte first (the logo's is 0).
const STORED: [u16; 5] = [SET_PRESET, SET_FAN, SET_BOOST, 0x0303, 0x0300];

const SECOND: Duration = Duration::from_secs(1);

/// The preset buttons, as the window labels them.
const PRESETS: [&str; 4] = ["Silent", "Balanced", "Performance", "Custom"];

/// A small seeded random source, so a failing run can be run again.
struct Rng(u64);

impl Rng {
    /// A number below `n` (xorshift64).
    fn below(&mut self, n: u16) -> u16 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        u16::try_from(self.0 % u64::from(n)).expect("below n")
    }

    /// One of `items`.
    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        let n = u16::try_from(items.len()).expect("a short list");
        items[usize::from(self.below(n))]
    }

    fn chance(&mut self, per_thousand: u16) -> bool {
        self.below(1000) < per_thousand
    }
}

/// What the app may know of a weak charge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Weak {
    No,
    /// Plugged in, and no charger read came since.
    Unread,
    /// Plugged in, and read.
    Read,
}

/// The shell over fakes, the world around it, and the mock clocks.
struct Soak {
    f: Fixture,
    power: Sender<PowerEvent>,
    now: Instant,
    wall: SystemTime,
    rng: Rng,
    asleep: bool,
    weak: Weak,
    /// Steps left of a spell of failed sends.
    failing_left: u32,
    /// Every command sent so far, as the fake's list is emptied each step.
    sent: Vec<Command>,
    zones: Zones,
    /// Whether a run may have failed partway since the last check.
    may_cut: bool,
    /// Steps left of a spell of failed reads.
    reads_failing_left: u32,
    /// Whether the last step was on battery.
    was_on_battery: bool,
    /// Until when a sleep, wake or open again may still send the saved
    /// preset at once (at its pause's end), so no charger wait is checked.
    quiet_until: Option<Instant>,
    /// The charger reads since a weak charge went, while they are counted.
    full_reads: Option<u8>,
    /// The charger wait (ticket 263) being checked: when it began, how,
    /// and whether Performance or Custom was saved then.
    charger_back: Option<(Instant, Back, bool)>,
    seen: Seen,
}

/// How often the run met each case, so a run that misses them fails.
#[derive(Debug, Default)]
struct Seen {
    clicks: u32,
    failed_clicks: u32,
    sleeps: u32,
    opens_again: u32,
    weak_reads: u32,
    battery_sends: u32,
    read_spells: u32,
    gpu_fails: u32,
    /// Charger waits checked whole with Performance or Custom saved.
    ac_waits: u32,
    poll_waits: u32,
}

/// How the full charger came back from the battery presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Back {
    /// An `OnAc` with the Razer charger.
    Ac,
    /// A weak charge gone, seen at the second full read on the polls.
    Poll,
}

impl Soak {
    fn new(config: Config, seed: u64) -> Self {
        let f = fixture(config);
        let (power, events) = channel();
        f.shell.listen_for_power(events);
        fake(&f, |c| c.cpu_celsius = Some(50));
        Self {
            f,
            power,
            now: Instant::now(),
            wall: SystemTime::now(),
            rng: Rng(seed),
            asleep: false,
            weak: Weak::No,
            failing_left: 0,
            sent: Vec::new(),
            zones: Zones::default(),
            may_cut: false,
            reads_failing_left: 0,
            was_on_battery: false,
            quiet_until: None,
            full_reads: None,
            charger_back: None,
            seen: Seen::default(),
        }
    }

    /// One second of the world: maybe one random event, then a tick.
    fn random_step(&mut self) {
        let roll = self.rng.below(1000);
        let mut clicked = None;
        match roll {
            0..=2 => self.sleep_or_wake(),
            _ if self.asleep => {}
            3..=6 => self.swap_battery(),
            7..=9 => self.swap_weak(),
            10..=11 => self.open_again(),
            12..=16 => self.fail_some_runs(),
            17..=36 => clicked = self.click_something(),
            37..=46 => self.change_heat(),
            47..=49 => FAKE_MIC.set(self.rng.pick(&[None, Some(false), Some(true)])),
            50..=52 => self.fail_some_reads(),
            _ => {}
        }
        self.second();
        self.check(clicked);
    }

    /// One second passes: the Slint timers (the pauses) run, then a tick,
    /// unless the laptop sleeps: Windows freezes the app then, and only the
    /// wall clock goes on.
    fn second(&mut self) {
        self.wall += SECOND;
        // A run cut partway, or a closed handle that fails the second run
        // of the quit preset, can leave a send half done.
        self.may_cut |= fake(&self.f, |c| {
            c.fails_after.is_some() || c.not_connected_runs > 0
        });
        if !self.asleep {
            self.now += SECOND;
            i_slint_backend_testing::mock_elapsed_time(SECOND);
            self.f.shell.tick_at(self.now, self.wall);
        }
        if self.failing_left > 0 {
            self.failing_left -= 1;
            if self.failing_left == 0 {
                fake(&self.f, |c| {
                    c.fails = false;
                    c.fails_after = None;
                });
            }
        }
        if self.reads_failing_left > 0 {
            self.reads_failing_left -= 1;
            if self.reads_failing_left == 0 {
                self.reads_work_again();
            }
        }
    }

    /// A spell of failed reads: the charger (only with the Razer one in, so
    /// a weak charge stays known), the lid logo, the firmware, or the power
    /// source (unknown: the battery presets run).
    fn fail_some_reads(&mut self) {
        let kind = self.rng.below(4);
        let weak = self.weak;
        fake(&self.f, |c| match kind {
            0 if weak == Weak::No => c.charger = FakeCharger::Fails,
            1 => c.logo_reply = None,
            2 => c.firmware = None,
            _ => FAKE_SOURCE_UNKNOWN.set(true),
        });
        self.reads_failing_left = self
            .reads_failing_left
            .max(1 + u32::from(self.rng.below(60)));
        self.seen.read_spells += 1;
    }

    fn reads_work_again(&self) {
        fake(&self.f, |c| {
            if matches!(c.charger, FakeCharger::Fails) {
                c.charger = FakeCharger::Razer;
            }
            // The laptop turns the logo on again by itself after a wake.
            c.logo_reply.get_or_insert_with(|| vec![0, 4, 1]);
            c.firmware.get_or_insert_with(|| vec![1, 6]);
        });
        FAKE_SOURCE_UNKNOWN.set(false);
    }

    /// Goes to sleep, or wakes. Sometimes both are read at one tick, and
    /// sometimes the charger is swapped in the sleep, with no event.
    fn sleep_or_wake(&mut self) {
        self.pause_begins();
        if self.asleep {
            if self.rng.chance(300) {
                FAKE_ON_BATTERY.set(!FAKE_ON_BATTERY.get());
            }
            self.wake();
        } else if self.rng.chance(100) {
            self.send(PowerEvent::Suspending);
            self.send(PowerEvent::Resumed);
        } else {
            self.sleep();
        }
    }

    fn sleep(&mut self) {
        self.send(PowerEvent::Suspending);
        // The app reads it at the next tick, then Windows freezes it.
        self.second();
        self.asleep = true;
        self.seen.sleeps += 1;
    }

    fn wake(&mut self) {
        self.pause_begins();
        self.send(PowerEvent::Resumed);
        self.asleep = false;
    }

    fn swap_battery(&mut self) {
        let on_battery = !FAKE_ON_BATTERY.get();
        FAKE_ON_BATTERY.set(on_battery);
        self.send(if on_battery {
            PowerEvent::OnBattery
        } else {
            PowerEvent::OnAc
        });
    }

    /// A USB-C monitor in place of the Razer charger, or back: Windows sees
    /// no power change.
    fn swap_weak(&mut self) {
        let weak = self.weak == Weak::No;
        if self.weak == Weak::Read {
            self.full_reads = Some(0);
        }
        self.weak = if weak { Weak::Unread } else { Weak::No };
        let charger = if weak {
            FakeCharger::UsbC
        } else {
            FakeCharger::Razer
        };
        fake(&self.f, |c| c.charger = charger);
    }

    fn open_again(&mut self) {
        let opened = if self.rng.chance(250) {
            Reopened::Failed
        } else {
            Reopened::Opened
        };
        FAKE_REOPENED.set(opened);
        self.pause_begins();
        self.seen.opens_again += 1;
    }

    /// A spell of failed sends: all fail, or each run is cut after a few
    /// commands, or a few runs find the handle closed.
    fn fail_some_runs(&mut self) {
        let kind = self.rng.below(3);
        let spell = 1 + u32::from(self.rng.below(30));
        let cut = usize::from(self.rng.below(6));
        fake(&self.f, |c| match kind {
            0 => c.fails = true,
            1 => c.fails_after = Some(cut),
            _ => c.not_connected_runs = cut,
        });
        self.failing_left = self.failing_left.max(spell);
    }

    /// The CPU and GPU heat now, so the fan guard and the heat popup come
    /// and go; sometimes a read fails, and the GPU may sleep.
    fn change_heat(&mut self) {
        let celsius = (!self.rng.chance(100)).then(|| self.rng.pick(&[40, 55, 70, 85, 95, 99]));
        fake(&self.f, |c| c.cpu_celsius = celsius);
        let gpu = self.rng.pick(&[
            FakeGpu::Asleep,
            FakeGpu::Fails,
            FakeGpu::Celsius(50),
            FakeGpu::Celsius(75),
            FakeGpu::Celsius(88),
            FakeGpu::Celsius(95),
        ]);
        FAKE_GPU.set(gpu);
    }

    /// Clicks a preset, the lid logo or the vapor light. Returns the preset
    /// clicked, if one was, and whether its send was sure to fail.
    fn click_something(&mut self) -> Option<(&'static str, bool)> {
        let pick = usize::from(self.rng.below(6));
        if let Some(&preset) = PRESETS.get(pick) {
            let before = self.f.shell.app().config().preset;
            let sure_fail = fake(&self.f, |c| {
                c.fails || c.fails_after.is_some() || c.not_connected_runs > 0
            });
            if !click_if_there(&self.f, Button, preset) {
                return None;
            }
            self.seen.clicks += 1;
            if sure_fail {
                // Rule of ticket 146: a failed send is never kept.
                assert_eq!(self.f.shell.app().config().preset, before, "{preset}");
                self.seen.failed_clicks += 1;
            }
            return Some((preset, sure_fail));
        }
        let switch = ["Lid logo", "Vapor chamber light"][pick - PRESETS.len()];
        click_if_there(&self.f, Switch, switch);
        None
    }

    fn send(&self, event: PowerEvent) {
        self.power.send(event).unwrap();
    }

    /// A sleep, wake or open again sends the saved preset at its pause's
    /// end, with no charger wait (ticket 263): no wait is checked until
    /// that pause surely ended.
    fn pause_begins(&mut self) {
        self.quiet_until = Some(self.now + RESUME_PAUSE + 2 * SECOND);
        self.charger_back = None;
        self.full_reads = None;
    }

    /// No mode write of a preset the battery does not run (Custom) within
    /// [`CHARGER_STEADY`] of the
    /// full charger coming back from the battery presets (ticket 263): an
    /// `OnAc` with the Razer charger in, from that step on; or a weak
    /// charge gone, from the second step with a charger read that worked
    /// since, at or before the app's second full poll read (it needs two in
    /// a row; a click's read counts here too). The app starts its wait at
    /// that tick or later, so it waits at least as long as checked here. An unknown source's end is not checked: the run does not know
    /// when the app read it unknown.
    fn check_charger_wait(&mut self, sent: &[Command], asked: &[Command], may_cut: bool) {
        let on_battery = FAKE_ON_BATTERY.get();
        let plugged = std::mem::replace(&mut self.was_on_battery, on_battery) && !on_battery;
        if self.asleep || self.quiet_until.is_some_and(|until| self.now <= until) {
            self.charger_back = None;
            self.full_reads = None;
            return;
        }
        // The charger gone again: a later return starts a new check.
        if on_battery || self.weak != Weak::No || FAKE_SOURCE_UNKNOWN.get() {
            self.full_reads = None;
            self.charger_back = None;
        }
        if plugged && self.weak == Weak::No {
            self.arm(Back::Ac);
        }
        let read_worked = fake(&self.f, |c| !matches!(c.charger, FakeCharger::Fails));
        if let Some(reads) = self.full_reads
            && read_worked
            && asked.contains(&Charger::query())
        {
            self.full_reads = Some(reads + 1);
            if reads + 1 == 2 {
                self.full_reads = None;
                self.arm(Back::Poll);
            }
        }
        let Some((back, how, full_saved)) = self.charger_back else {
            return;
        };
        if self.now.saturating_duration_since(back) >= CHARGER_STEADY {
            self.charger_back = None;
            if full_saved {
                match how {
                    Back::Ac => self.seen.ac_waits += 1,
                    Back::Poll => self.seen.poll_waits += 1,
                }
            }
            return;
        }
        // Custom with the fans on auto and the lowest boosts, whole, then
        // a battery preset at once (unless the run may have been cut), is
        // the two-step end of a manual fan (ticket 298), safe on battery
        // too: not a full power preset.
        let step = razer_proto::Custom {
            cpu: razer_proto::CpuBoost::new(0, &BLADE_18).unwrap(),
            gpu: razer_proto::GpuBoost::new(0, &BLADE_18).unwrap(),
            fan: razer_proto::FanMode::Auto,
        }
        .commands(&BLADE_18);
        let two_step_at = |at: usize| {
            let rest = &sent[at..];
            // A step cut partway ends the run's sends.
            (may_cut && step.starts_with(rest))
                || rest.starts_with(&step)
                    && rest.get(step.len()).map_or(may_cut, |next| {
                        next.id == SET_PRESET && runs_on_battery(next.args[2])
                    })
        };
        // The step's own later zone writes are part of it.
        let step_zones = |at: usize| {
            (0..at)
                .rev()
                .take(step.len())
                .any(|start| sent[start..].starts_with(&step) && at < start + step.len())
        };
        assert!(
            !sent.iter().enumerate().any(|(at, c)| c.id == SET_PRESET
                && (c.args[2] == BLADE_18.custom.mode && !two_step_at(at) && !step_zones(at))),
            "Custom within the charger's wait ({how:?}): {sent:?}"
        );
    }

    fn arm(&mut self, how: Back) {
        let saved = self.f.shell.app().config().preset;
        let full_saved = !saved.offered_on_battery(&BLADE_18);
        self.charger_back = Some((self.now, how, full_saved));
    }

    /// The rules of ticket 146 for what this step sent, and the kept lists.
    fn check(&mut self, clicked: Option<(&str, bool)>) {
        let may_cut = std::mem::take(&mut self.may_cut);
        let (sent, asked) = fake(&self.f, |c| {
            (std::mem::take(&mut c.sent), std::mem::take(&mut c.asked))
        });
        sent.iter().for_each(assert_in_range);
        self.zones.check_custom_writes(&sent);
        // A weak charge counts from the step after the first read of it:
        // only a read tells the app (ticket 136).
        let battery_presets = FAKE_ON_BATTERY.get() || self.weak == Weak::Read;
        if battery_presets {
            assert_battery_safe(&sent, may_cut);
            self.seen.battery_sends += u32::from(sent.iter().any(|c| c.id == SET_PRESET));
        }
        self.check_charger_wait(&sent, &asked, may_cut);
        if self.weak == Weak::Unread && asked.contains(&Charger::query()) {
            self.weak = Weak::Read;
            self.seen.weak_reads += 1;
        }
        if let Some((preset, true)) = clicked
            && !battery_presets
        {
            let saved = format!("{:?}", self.f.shell.app().config().preset) == preset;
            for (view, chosen) in [
                ("window", selected_preset(&self.f)),
                ("flyout", flyout_selected_preset(&self.f)),
            ] {
                assert!(
                    chosen != preset || saved,
                    "a failed {preset} shown as done in the {view}"
                );
            }
        }
        let kept = self.f.shell.kept();
        // The fake's other sensors read fine: a sampler error is the GPU's.
        self.seen.gpu_fails +=
            u32::from(FAKE_GPU.get() == FakeGpu::Fails && kept.sampler_errors > 0);
        assert!(kept.said_lately <= 16, "{kept:?}");
        assert_eq!(kept.stopped_parts, 0, "{kept:?}");
        assert!(kept.sampler_errors <= 8, "{kept:?}");
        assert!(kept.app_read_errors <= 8, "{kept:?}");
        assert!(kept.pauses <= 3, "{kept:?}");
        self.sent.extend(sent);
    }
}

/// Clicks the one control with `label` in the window; it must show.
fn click(soak: &Soak, role: AccessibleRole, label: &str) {
    assert!(click_if_there(&soak.f, role, label), "{label}");
}

/// Runs `change` on the fake controller.
fn fake<T>(f: &Fixture, change: impl FnOnce(&mut FakeController) -> T) -> T {
    change(&mut f.shell.app().machine_mut().controller.inner)
}

/// Clicks the one control with `label`, if one shows. Returns whether it did.
fn click_if_there(f: &Fixture, role: AccessibleRole, label: &str) -> bool {
    let found: Vec<_> = ElementHandle::find_by_accessible_label(&f.shell.window(), label)
        .filter(|element| element.accessible_role() == Some(role))
        .collect();
    let [control] = &found[..] else {
        return false;
    };
    control.mock_single_click(PointerEventButton::Left);
    true
}

fn manual_fan(preset: Preset) -> Config {
    let mut config = Config {
        preset,
        lighting: Some(Lighting {
            brightness: 80,
            colour: Rgb::new(0x20, 0x80, 0xFF),
            vapor_light: true,
        }),
        ..Config::default()
    };
    config.custom.fan_rpm = Some(3500);
    config
}

/// Ends the run calm: awake, no failures, and checks that every pause
/// ended.
fn settle(soak: &mut Soak) {
    if soak.asleep {
        soak.wake();
    }
    fake(&soak.f, |c| {
        c.fails = false;
        c.fails_after = None;
        c.not_connected_runs = 0;
    });
    soak.failing_left = 0;
    soak.reads_failing_left = 0;
    soak.reads_work_again();
    FAKE_GPU.set(FakeGpu::Asleep);
    for _ in 0..10 {
        soak.second();
        soak.check(None);
    }
    assert_eq!(soak.f.shell.kept().pauses, 0);
}

fn soak(preset: Preset, seed: u64) -> Seen {
    let mut soak = Soak::new(manual_fan(preset), seed);
    for _ in 0..20_000 {
        soak.random_step();
    }
    settle(&mut soak);
    let met = &soak.seen;
    let each = [
        met.clicks,
        met.failed_clicks,
        met.sleeps,
        met.opens_again,
        met.weak_reads,
        met.battery_sends,
        met.read_spells,
        met.gpu_fails,
    ];
    assert!(each.iter().all(|&count| count >= 5), "{met:?}");
    soak.seen
}

#[test]
fn a_long_run_from_a_manual_custom_keeps_the_rules_and_its_lists_small() {
    soak(Preset::Custom, 0x9E37_79B9_7F4A_7C15);
}

#[test]
fn a_long_run_from_performance_keeps_the_rules_and_its_lists_small() {
    let met = soak(Preset::Performance, 0x2545_F491_4F6C_DD1D);

    // Rarer: a charger back with Custom saved (since ticket 307 the only
    // preset the battery does not run). This seed meets them; the Custom
    // run's does not, nor 39 others tried, as a pick on battery now keeps
    // Performance.
    assert!(met.ac_waits >= 1 && met.poll_waits >= 1, "{met:?}");
}

/// A usual day, in the tray: the controller is read every 10 s, a few
/// clicks, two charger pulls, a lunch sleep and the night's. Counts the set
/// commands, for the flash wear question (ticket 147 (c)): the polls send
/// none, so the count comes only from the starts, wakes, sleeps, swaps and
/// clicks.
#[test]
fn a_usual_day_sends_set_commands_only_at_its_events() {
    let mut soak = Soak::new(manual_fan(Preset::Balanced), 1);
    let hour = |h: u64| h * 3600;
    let mut quiet_from = None;
    for second in 0..hour(24) {
        match second {
            s if s == hour(1) => click(&soak, Button, "Silent"),
            // Unplugged, then plugged in again an hour later.
            s if [hour(2), hour(3), hour(10), hour(11)].contains(&s) => soak.swap_battery(),
            s if s == hour(4) => click(&soak, Button, "Performance"),
            s if s == hour(5) || s == hour(15) => soak.sleep(),
            s if s == hour(6) => soak.wake(),
            s if s == hour(7) => click(&soak, Switch, "Lid logo"),
            s if s == hour(8) => click(&soak, Button, "Balanced"),
            // After the click's own step.
            s if s == hour(8) + 1 => quiet_from = Some(soak.sent.len()),
            s if s == hour(9) => {
                assert_eq!(
                    soak.sent[quiet_from.unwrap()..].len(),
                    0,
                    "an hour with no event sends nothing"
                );
            }
            _ => {}
        }
        soak.second();
        soak.check(None);
    }
    let stored = soak
        .sent
        .iter()
        .filter(|c| STORED.contains(&c.id) && c.args.first() == Some(&VARIABLE_STORAGE))
        .count();
    // The counts in docs/NOTES.md (ticket 147): 7 preset sends of 4 zones,
    // 6 lighting sends (start, wake and one at each of the 4 charger
    // changes, ticket 244), one lid logo switch.
    assert_eq!((soak.sent.len(), stored), (90, 40), "{:?}", soak.sent);
}

/// A failed read said lately is forgotten after the quiet time of the
/// tick's clock, not the real one, so the soak sees it go, and is said
/// again when it fails again.
#[test]
fn a_read_error_said_is_forgotten_by_the_ticks_clock() {
    const GPU_FAILED: &str = "GPU: driver error";
    let f = fixture(Config::default());
    let now = Instant::now();
    let wall = SystemTime::now();
    let tick = |second: u32| {
        f.shell
            .tick_at(now + SECOND * second, wall + SECOND * second);
    };
    FAKE_GPU.set(FakeGpu::Fails);
    tick(0);
    assert!(f.shell.said_lately(GPU_FAILED));

    FAKE_GPU.set(FakeGpu::Asleep);
    // The ten minutes' quiet time, and a read after it.
    (1..=660).for_each(tick);
    assert!(!f.shell.said_lately(GPU_FAILED));

    FAKE_GPU.set(FakeGpu::Fails);
    (661..=720).for_each(tick);
    assert!(f.shell.said_lately(GPU_FAILED));
}
