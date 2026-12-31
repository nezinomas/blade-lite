//! Decides what to apply to the Blade 18 and keeps the user's settings.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::print_stdout,
    clippy::print_stderr
)]

mod apply;
mod autostart;
mod battery_preset;
mod battery_rate;
mod charge;
mod charger;
mod config;
mod instance;
mod keyboard_brightness;
mod log;
mod logo;
mod native_mode;
mod poll;
mod power_key;
mod query;
mod razer_software;
mod readings;
mod red_keys;
mod refresh;
mod touchpad;

pub use apply::{
    ApplyError, Controller, RESUME_PAUSE, apply, apply_fan_targets, apply_lighting,
    apply_lighting_dark, apply_performance, check, check_custom, manual_fan_reads, preset_differs,
    reset,
};
pub use autostart::{
    APPROVED_KEY, Autostart, AutostartError, RUN_KEY, RUN_VALUE, SHOWN_COMMAND_CHARS, TRAY_FLAG,
    autostart, set_autostart,
};
pub use battery_rate::{
    BATTERY_RATE, BatteryRate, DISPLAY_QUIET_POLLS, DISPLAY_ROUNDS, DISPLAY_SETTLE_POLLS,
    DisplayChange, RESUME_RATE_TRIES,
};
pub use charge::{ChargeError, charge_limit_on, set_charge_limit};
pub use charger::full_power_charger;
pub use config::{Config, ConfigError, CustomSettings, Lighting, Preset};
pub use instance::{
    APP_NAME, ArgsError, HW_PUT_BACK_HELPER, Launch, Quit, QuitWait, STILL_QUITTING, Start, Task,
    failed_task_code, launch, quit_first, start_instance,
};
pub use keyboard_brightness::{keyboard_brightness, set_vapor_light};
pub use log::{LOG_FILES, LOG_LINE_MAX, LOG_MAX_BYTES, Log, log_line};
pub use logo::{LogoError, logo_on, set_logo};
pub use native_mode::{NativeModeError, NativeModeState, native_mode_state, set_native_mode};
pub use poll::{GUARD_HEAT_INTERVAL, HEAT_INTERVAL, POLL_INTERVAL, PollSchedule, View};
pub use power_key::{
    BRIGHTNESS_HOLD_LIMIT, BRIGHTNESS_READ_GAP, FN_HOLD_LIMIT, POWER_KEY_PAUSE, PowerKeyPresses,
    StepPause, next_preset,
};
pub use query::{
    ControllerReadings, Query, Temperatures, chosen_native_mode, read_controller, read_temperatures,
};
pub use razer_software::{razer_software, razer_updater, razer_warning};
pub use readings::{HEALTH_EVERY, Readings, ReadingsSampler};
pub use red_keys::paint_red_keys;
pub use refresh::{
    DisplayError, RefreshRate, current_rate, panel_inactive, refresh_rates, set_refresh_rate,
};
pub use touchpad::{TOUCHPAD_KEY, TOUCHPAD_VALUE, TouchpadError, set_touchpad, touchpad_on};
