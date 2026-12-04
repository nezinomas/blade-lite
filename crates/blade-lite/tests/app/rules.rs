//! The rules of ticket 146 for what the app sends, shared by the app's
//! property tests (ticket 165) and the window tests' soak (ticket 147):
//! every value in the model's range, a fan target only with a manual
//! Custom, and on battery or a weak charge no preset but the model's
//! battery presets, no manual fan and no boost.

use std::collections::HashMap;

use razer_proto::{BLADE_18, Command, PerfMode};

pub const SET_PRESET: u16 = 0x0D02;
pub const SET_FAN: u16 = 0x0D01;
pub const SET_BOOST: u16 = 0x0D07;
const CPU_CLUSTER: u8 = 0x01;
const GPU_CLUSTER: u8 = 0x02;
/// The fan byte of a preset write: the controller picks the speed.
const FAN_AUTO: u8 = 0;

/// The storage byte `OpenRazer` calls the stored one.
pub const VARIABLE_STORAGE: u8 = 0x01;

/// Each preset write goes to a zone of the model, with a mode byte of the
/// model, and a manual fan only with Custom's; each boost is in the
/// model's range for its cluster. Both are stored writes.
pub fn assert_in_range(command: &Command) {
    let (bytes, custom) = (BLADE_18.mode_bytes, BLADE_18.custom);
    if [SET_PRESET, SET_BOOST].contains(&command.id) {
        assert_eq!(command.args[0], VARIABLE_STORAGE, "{command:?}");
    }
    match command.id {
        SET_PRESET => {
            let (zone, mode, fan) = (command.args[1], command.args[2], command.args[3]);
            assert!(BLADE_18.perf_zones.contains(&zone), "{command:?}");
            let modes = [bytes.silent, bytes.balanced, bytes.performance, custom.mode];
            assert!(modes.contains(&mode), "{command:?}");
            assert!(fan == FAN_AUTO || mode == custom.mode, "{command:?}");
        }
        SET_BOOST => {
            let max = match command.args[1] {
                CPU_CLUSTER => custom.cpu_max,
                GPU_CLUSTER => custom.gpu_max,
                _ => panic!("no such cluster: {command:?}"),
            };
            assert!(command.args[2] <= max, "{command:?}");
        }
        _ => {}
    }
}

/// On battery or a weak charge, no preset but the model's battery presets,
/// no manual fan and no boost goes. Custom with the fans on auto goes only
/// as the first step that ends a manual fan (the quit preset's, or a
/// change to another preset's), so a battery preset's write comes after
/// it, unless a run
/// may have failed partway (`may_cut`): the app then stops, as it should.
pub fn assert_battery_safe(sent: &[Command], may_cut: bool) {
    let quiet = |c: &Command| c.id == SET_PRESET && runs_on_battery(c.args[2]);
    for (at, command) in sent.iter().enumerate() {
        assert_ne!(command.id, SET_FAN, "a fan target on battery: {sent:?}");
        if command.id == SET_BOOST {
            assert_eq!(command.args[2], 0, "a boost on battery: {sent:?}");
        }
        if command.id != SET_PRESET {
            continue;
        }
        let (mode, fan) = (command.args[2], command.args[3]);
        assert!(
            (mode == BLADE_18.custom.mode || runs_on_battery(mode)) && fan == 0,
            "on battery: {sent:?}"
        );
        if mode == BLADE_18.custom.mode && !may_cut {
            assert!(
                sent[at..].iter().any(quiet),
                "Custom left on battery: {sent:?}"
            );
        }
    }
}

/// The last mode and fan byte written to each zone, so each Custom write
/// can be checked against what the controller runs. A zone missing is not
/// known: a failed run may or may not have written it.
#[derive(Debug, Default)]
pub struct Zones(HashMap<u8, (u8, u8)>);

impl Zones {
    /// Each boost goes only while every zone was last set to Custom, and
    /// each fan target only while every zone was last set to Custom with a
    /// manual fan (a mode write after it resets it), to a fan of the model,
    /// in the profile's range.
    pub fn check_custom_writes(&mut self, sent: &[Command]) {
        let custom = BLADE_18.custom;
        let all_custom = |zones: &Self, manual: bool| {
            BLADE_18.perf_zones.iter().all(|zone| {
                zones
                    .0
                    .get(zone)
                    .is_some_and(|&(mode, fan)| mode == custom.mode && (!manual || fan != FAN_AUTO))
            })
        };
        for command in sent {
            if command.id == SET_PRESET {
                let (zone, mode, fan) = (command.args[1], command.args[2], command.args[3]);
                self.0.insert(zone, (mode, fan));
            }
            if command.id == SET_BOOST {
                assert!(all_custom(self, false), "a boost with no Custom: {sent:?}");
            }
            if command.id != SET_FAN {
                continue;
            }
            assert!(
                all_custom(self, true),
                "a fan target with no manual Custom: {sent:?}"
            );
            let [storage, fan, speed] = command.args[..] else {
                panic!("{command:?}");
            };
            let rpm = u16::from(speed) * 100;
            assert_eq!(storage, VARIABLE_STORAGE, "{command:?}");
            assert!(custom.fan_zones.contains(&fan), "{command:?}");
            assert!(
                (custom.fan_rpm.min..=custom.fan_rpm.max).contains(&rpm),
                "{command:?}"
            );
        }
    }

    /// Forgets the zones of the mode writes in `unsure`: commands of a
    /// failed run that the controller may or may not have run.
    pub fn forget(&mut self, unsure: &[Command]) {
        for command in unsure.iter().filter(|c| c.id == SET_PRESET) {
            self.0.remove(&command.args[1]);
        }
    }

    /// On battery or a weak charge, no known zone runs a preset but the
    /// model's battery presets, or Custom with a manual fan.
    pub fn assert_battery_safe(&self) {
        let custom = BLADE_18.custom;
        for (zone, &(mode, fan)) in &self.0 {
            let preset = PerfMode::from_reply(&BLADE_18, *zone, &[VARIABLE_STORAGE, *zone, mode]);
            assert!(
                preset.is_none_or(|preset| BLADE_18.battery_presets.contains(&preset))
                    && !(mode == custom.mode && fan != FAN_AUTO),
                "zone {zone} runs {mode:#x} with fan {fan} on battery"
            );
        }
    }
}

/// Whether `mode` is the byte of one of the model's battery presets.
pub fn runs_on_battery(mode: u8) -> bool {
    PerfMode::from_reply(&BLADE_18, 1, &[VARIABLE_STORAGE, 1, mode])
        .is_some_and(|preset| BLADE_18.battery_presets.contains(&preset))
}
