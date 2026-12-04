//! What differs between laptop models, kept as data.
//! Adding a model means adding a profile, not changing the code.

use crate::charge::SAFE_PERCENT;
use crate::colour::FRAME_ROW_HEAD;
use crate::{
    ChargeLimit, Charger, CustomLimits, FirmwareVersion, Logo, MAX_ARGS, NativeMode, PerfMode,
    PerfModeBytes, PowerKey, RPM_STEP, RedKey, RpmRange, VaporLight,
};

/// How the controller shows up on USB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsbId {
    pub vendor_id: u16,
    pub product_id: u16,
    /// The interface that takes the 90-byte report.
    pub interface_number: i32,
    /// That interface has many collections. Only this one takes the report.
    pub usage_page: u16,
    pub usage: u16,
    /// The device's USB interfaces, `MI_00` up, each with Windows' `HidUsb`
    /// driver. `tools/Set-RazerUsbSuspend.ps1` sets USB suspend on these;
    /// a change here also needs its `MI_0[0-3]` pattern changed.
    pub hid_interfaces: u8,
}

/// The keyboard's lighting grid. Each key is at a row and a column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyGrid {
    pub rows: u8,
    pub columns: u8,
    /// `(row, column)` positions that have no key. They stay black.
    pub no_key: &'static [(u8, u8)],
}

impl KeyGrid {
    /// True if a key is at this position.
    #[must_use]
    pub fn has_key(&self, row: u8, column: u8) -> bool {
        !self.no_key.contains(&(row, column))
    }
}

/// One laptop model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelProfile {
    pub name: &'static str,
    pub usb: UsbId,
    /// The keyboard LEDs a brightness change sets, in the order Synapse
    /// sets them.
    pub brightness_leds: &'static [u8],
    /// The vapor-chamber light, set after the keyboard, or `None` if the
    /// model has none. Its LED must not be one of
    /// [`ModelProfile::brightness_leds`].
    pub vapor_light: Option<VaporLight>,
    pub keys: KeyGrid,
    /// The presets the model offers.
    pub presets: &'static [PerfMode],
    /// The controller's mode byte of each preset. Each one, and
    /// [`CustomLimits::mode`], must differ from the others.
    pub mode_bytes: PerfModeBytes,
    /// The presets that run on battery. They must be in
    /// [`ModelProfile::presets`] and hold Balanced, which runs in place of
    /// the others. Custom never runs on battery.
    pub battery_presets: &'static [PerfMode],
    /// The zones a preset change sets, in the order Synapse sets them.
    pub perf_zones: &'static [u8],
    /// What the Custom preset accepts.
    pub custom: CustomLimits,
    /// The panel's native modes. Empty if the panel has only one.
    pub native_modes: &'static [NativeMode],
    /// The laptop's own panels, by the EDID maker letters and product code
    /// Windows reads from them: a display with one of them is the panel
    /// however Windows says it is connected (in NVIDIA-only mode it says
    /// a `DisplayPort` monitor, ticket 282). Empty if Windows always says
    /// internal.
    pub panels: &'static [([u8; 3], u16)],
    /// The lid logo light, or `None` if the model has none.
    pub logo: Option<Logo>,
    /// The battery charge limit, or `None` if the model has none.
    pub charge_limit: Option<ChargeLimit>,
    /// The charger read, or `None` if the model has none: then any
    /// charger counts as full power.
    pub charger: Option<Charger>,
    /// The key painted red while the touchpad is off, or `None` if the
    /// model has none. It must be a key of [`ModelProfile::keys`].
    pub touchpad_key: Option<RedKey>,
    /// The key painted red while the mic is muted, or `None` if the model
    /// has none. It must be a key of [`ModelProfile::keys`].
    pub mic_key: Option<RedKey>,
    /// The key that steps through [`ModelProfile::presets`], or `None` if
    /// the model has none.
    pub power_key: Option<PowerKey>,
    /// The controller firmware versions the app is checked on. Another
    /// version gets a warning; the app still sends.
    pub firmware: &'static [FirmwareVersion],
}

impl ModelProfile {
    /// Whether the profile keeps the rules its fields name: each mode byte
    /// differs from the others and from Custom's, and the battery presets
    /// are offered presets that hold Balanced, and at least one firmware
    /// version is listed. Also that the protocol can send what it names
    /// (ticket 267): the fan range in whole hundreds, low to high, not 0,
    /// each a byte once divided, a key row's frame in one report, and a
    /// charge limit its command takes. Each profile must be checked with it
    /// at build time (`const _: () = assert!(...is_valid())`, as
    /// [`BLADE_18`] is): code such as the fan slider relies on it.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        let bytes = self.mode_bytes;
        let mut rest: &[u8] = &[
            bytes.silent,
            bytes.balanced,
            bytes.performance,
            self.custom.mode,
        ];
        while let [first, others @ ..] = rest {
            if holds_byte(others, *first) {
                return false;
            }
            rest = others;
        }
        let mut battery = self.battery_presets;
        while let [first, others @ ..] = battery {
            if !holds(self.presets, *first) {
                return false;
            }
            battery = others;
        }
        holds(self.battery_presets, PerfMode::Balanced)
            && !self.firmware.is_empty()
            && fan_range_sendable(self.custom.fan_rpm)
            && frame_row_fits(self.keys.columns)
            && charge_limit_safe(self.charge_limit)
            && panel_makers_are_letters(self.panels)
    }
}

/// Whether each panel's EDID maker is three capital letters, the only ones
/// an EDID id can hold, so a typo can't leave the panel never found.
const fn panel_makers_are_letters(mut panels: &[([u8; 3], u16)]) -> bool {
    while let [([a, b, c], _), others @ ..] = panels {
        if !(a.is_ascii_uppercase() && b.is_ascii_uppercase() && c.is_ascii_uppercase()) {
            return false;
        }
        panels = others;
    }
    true
}

/// Whether the charge limit, if any, is in the range its command takes.
const fn charge_limit_safe(limit: Option<ChargeLimit>) -> bool {
    match limit {
        Some(limit) => {
            *SAFE_PERCENT.start() <= limit.percent && limit.percent <= *SAFE_PERCENT.end()
        }
        None => true,
    }
}

/// Whether each speed in `range` can be sent: low to high, whole
/// [`RPM_STEP`]s, never 0 (a stopped fan), and the top one a byte once
/// divided by it.
const fn fan_range_sendable(range: RpmRange) -> bool {
    range.min >= RPM_STEP
        && range.min <= range.max
        && range.min.is_multiple_of(RPM_STEP)
        && range.max.is_multiple_of(RPM_STEP)
        && range.max / RPM_STEP <= u8::MAX as u16
}

/// Whether a frame row of `columns` keys, 3 colour bytes each, fits the
/// args of one report.
const fn frame_row_fits(columns: u8) -> bool {
    FRAME_ROW_HEAD + 3 * columns as usize <= MAX_ARGS
}

const fn holds_byte(mut bytes: &[u8], byte: u8) -> bool {
    while let [first, others @ ..] = bytes {
        if *first == byte {
            return true;
        }
        bytes = others;
    }
    false
}

const fn holds(mut modes: &[PerfMode], mode: PerfMode) -> bool {
    while let [first, others @ ..] = modes {
        if *first as u8 == mode as u8 {
            return true;
        }
        modes = others;
    }
    false
}

/// The Blade 18 (RZ09-0529), from the stage 1 capture.
pub const BLADE_18: ModelProfile = ModelProfile {
    name: "Blade 18 (RZ09-0529)",
    usb: UsbId {
        vendor_id: 0x1532,
        product_id: 0x02C7,
        interface_number: 2,
        usage_page: 0x01,
        usage: 0x02,
        hid_interfaces: 4,
    },
    brightness_leds: &[0x05],
    // Synapse sets it after the keyboard, at the same level. Level 0 turns
    // it off (seen on the laptop, 2026-11-08).
    vapor_light: Some(VaporLight { led: 0x26 }),
    // Synapse keeps these positions black in every frame.
    keys: KeyGrid {
        rows: 7,
        columns: 19,
        no_key: &[
            (0, 0),
            (1, 0),
            (1, 14),
            (2, 0),
            (2, 14),
            (3, 0),
            (3, 13),
            (3, 14),
            (4, 0),
            (4, 2),
            (4, 13),
            (4, 14),
            (5, 0),
            (5, 4),
            (5, 7),
            (5, 8),
            (6, 0),
        ],
    },
    presets: &[PerfMode::Silent, PerfMode::Balanced, PerfMode::Performance],
    // From the Synapse capture of this laptop.
    mode_bytes: PerfModeBytes {
        silent: 0x05,
        balanced: 0x00,
        performance: 0x02,
    },
    // Custom runs as Balanced on battery. Performance runs there too
    // (user, 2026-12-04, ticket 307).
    battery_presets: &[PerfMode::Silent, PerfMode::Balanced, PerfMode::Performance],
    // Synapse sets all four. r-helper sets only 1 and 2.
    perf_zones: &[1, 2, 3, 4],
    custom: CustomLimits {
        // From the Synapse capture.
        mode: 0x04,
        // Synapse sent levels 0 to 3 for both.
        cpu_max: 3,
        gpu_max: 3,
        // Only speeds seen to work here: 1600 is the lowest Synapse sent,
        // 4500 the highest r-helper set and read back.
        fan_rpm: RpmRange {
            min: 1600,
            max: 4500,
        },
        // Two fans. Synapse sets and reads only these.
        fan_zones: &[1, 2],
    },
    // From Synapse's code ("Mini LED Panel Resolution"), not a capture.
    native_modes: &[
        NativeMode {
            id: 0,
            width: 3840,
            height: 2400,
            hz: 240,
        },
        NativeMode {
            id: 1,
            width: 1920,
            height: 1200,
            hz: 440,
        },
    ],
    // Read on the laptop 2026-11-18 (Windows' EDID ids, ticket 282): BOE
    // NE180QAM-NZ1. Other panels this model may ship with are not known.
    panels: &[(*b"BOE", 0x0D54)],
    // The capture's logo LED. Synapse sends storage 0 for the logo, not
    // the 1 it sends for the keyboard. On the laptop a read with 0 gives
    // the state just set; a read with 1 gives another stored value that the
    // set does not change.
    logo: Some(Logo {
        led: 0x04,
        storage: 0x00,
    }),
    // Synapse offers only 80% on this model.
    charge_limit: Some(ChargeLimit { percent: 80 }),
    // Read on the laptop (2026-11-10): `13` with the Razer charger, `04`
    // with a USB-C monitor that charges it, `00` with no charger.
    charger: Some(Charger {
        full_power: [0x13, 0x13],
    }),
    // Numpad ".", with a touchpad icon on the second layer (Num Lock off).
    // Found by eye on the laptop.
    touchpad_key: Some(RedKey {
        row: 5,
        column: 17,
        plain_with_num_lock: true,
    }),
    // Numpad 0, with a mic icon on the second layer (Num Lock off). Fn + mic
    // sends Win + Alt + K (read on the laptop, 2026-11-11). Found by eye.
    mic_key: Some(RedKey {
        row: 5,
        column: 16,
        plain_with_num_lock: true,
    }),
    // Fn + numpad Enter, with a power-mode icon. Read on the laptop
    // (2026-11-07): `04 0A D3` while held, `04 00` on release.
    power_key: Some(PowerKey {
        interface_number: 1,
        usage_page: 0x01,
        usage: 0x00,
        // `MI_01&Col04` sends the key reports; Col05, of the same usage,
        // sends a `05` report at each USB wake (ticket 202, read
        // 2026-11-14).
        collection: Some(0x04),
        report_id: 0x04,
        report_len: 16,
        code: 0xD3,
        // With Num Lock on, the same keys send only `04 0A`, and Windows
        // gets a plain Enter (read on the laptop 2026-11-10).
        fn_code: 0x0A,
    }),
    // 1.6 on this laptop (`blade-dev probe`); r-helper's owner saw 1.7.
    firmware: &[
        FirmwareVersion { major: 1, minor: 6 },
        FirmwareVersion { major: 1, minor: 7 },
    ],
};

const _: () = assert!(BLADE_18.is_valid());
