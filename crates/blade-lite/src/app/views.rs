//! The views the windows show, built from the app's state.

use blade_core::{
    ApplyError, Controller, ControllerReadings, DisplayError, Preset, Query, Readings,
    chosen_native_mode, current_rate, native_mode_state, panel_inactive, read_controller,
    read_temperatures, refresh_rates, touchpad_on,
};
use platform::{DisplayApi, KeyInjector, Registry};
use razer_proto::{Brightness, Celsius, NativeMode};
use ui::{
    DisplayState, DisplayView, Header, HeaderState, KeyboardState, KeyboardView, PerformanceState,
    PerformanceView,
};

use super::{App, AppError};

impl<C, D, R, K> App<C, D, R, K>
where
    C: Controller + Query,
    D: DisplayApi,
    R: Registry,
    K: KeyInjector,
{
    /// The header, with the controller's readings added to `readings`.
    /// The reads that failed are kept in [`read_errors`](Self::read_errors).
    pub fn header(&mut self, readings: Readings) -> Header {
        let controller = read_controller(&mut self.machine.controller, self.model);
        self.header_with(readings, controller)
    }

    /// The header without reading the controller, such as while Razer's
    /// own software may talk to it: the CPU temperature and fans show
    /// unknown, and no read failed.
    pub fn header_unread(&mut self, readings: Readings) -> Header {
        self.header_with(readings, ControllerReadings::unread(self.model))
    }

    fn header_with(&mut self, readings: Readings, controller: ControllerReadings) -> Header {
        self.read_errors = controller.errors;
        self.cpu_celsius = celsius(controller.cpu);
        self.controller_gpu_celsius = celsius(controller.gpu);
        Header::new(&HeaderState {
            model: self.model,
            on_battery: self.on_battery(),
            weak_charge: self.power.is_weak(),
            readings,
            cpu_celsius: controller.cpu,
            fans: controller.fans,
        })
    }

    /// One line per controller read that failed when the header was last
    /// made, such as `fan 1: Busy`.
    #[must_use]
    pub fn read_errors(&self) -> &[String] {
        &self.read_errors
    }

    /// Reads only the temperatures (one controller read), for the heat
    /// warning while no view shows. A failed read is kept in
    /// [`read_errors`](Self::read_errors).
    pub fn read_cpu_temperature(&mut self) {
        let (temperatures, errors) = read_temperatures(&mut self.machine.controller);
        self.read_errors = errors;
        self.cpu_celsius = celsius(temperatures.cpu);
        self.controller_gpu_celsius = celsius(temperatures.gpu);
    }

    /// The CPU temperature in °C last read, or `None` if it could not be
    /// read.
    #[must_use]
    pub fn cpu_celsius(&self) -> Option<u32> {
        self.cpu_celsius
    }

    /// The GPU temperature in °C from the controller's last read, or `None`
    /// if the GPU slept or it could not be read: a stand-in when NVML fails
    /// (ticket 293).
    #[must_use]
    pub fn controller_gpu_celsius(&self) -> Option<u32> {
        self.controller_gpu_celsius
    }

    #[must_use]
    pub fn performance_view(&self) -> PerformanceView {
        PerformanceView::new(&PerformanceState {
            model: self.model,
            preset: self.config.preset,
            on_battery: self.battery_presets(),
            custom: self.config.custom,
            charge_limit_on: self.charge_limit_on,
        })
    }

    /// The preset that runs now: on battery a preset not offered there
    /// runs as another one.
    #[must_use]
    pub fn running_preset(&self) -> Preset {
        self.config
            .preset
            .running(self.battery_presets(), self.model)
    }

    /// # Errors
    ///
    /// See [`AppError`].
    pub fn display_view(&mut self) -> Result<DisplayView, AppError> {
        let chosen = chosen_native_mode(&mut self.machine.controller, self.model);
        self.native_mode = chosen.as_ref().ok().copied().flatten();
        self.display_view_with(Some(chosen?.ok_or(AppError::UnknownNativeMode)?))
    }

    /// The display view without reading the controller, such as while
    /// Razer's own software may talk to it: with the native mode last read
    /// or set, or none chosen if none is known (Razer's software may have
    /// changed it since). The rates are read from Windows.
    ///
    /// # Errors
    ///
    /// See [`AppError`]: only the Windows display reads can fail.
    pub fn display_view_unread(&self) -> Result<DisplayView, AppError> {
        self.display_view_with(self.native_mode)
    }

    /// A panel that is no active display, such as with the lid closed,
    /// shows a note, not an error (ticket 310). Two displays that count as
    /// the panel stay an error.
    fn display_view_with(&self, chosen: Option<NativeMode>) -> Result<DisplayView, AppError> {
        let displays = &self.machine.displays;
        let offered = match refresh_rates(displays) {
            Err(DisplayError::NoInternalPanel) if panel_inactive(displays) => {
                let sixty_hz = self.config.sixty_hz_on_battery;
                return Ok(DisplayView::panel_off(self.model, sixty_hz));
            }
            offered => offered?,
        };
        Ok(DisplayView::new(&DisplayState {
            model: self.model,
            offered,
            current: current_rate(displays)?,
            native: chosen
                .map(|chosen| native_mode_state(chosen, self.model, displays))
                .transpose()?,
            sixty_hz_on_battery: self.config.sixty_hz_on_battery,
            on_battery: self.on_battery(),
        }))
    }

    /// The logo switch is hidden if its state could not be read, the vapor
    /// light switch if the model has none. A touchpad state that can't be
    /// read is `None`, so it fails no other part.
    ///
    /// # Errors
    ///
    /// See [`AppError`].
    pub fn keyboard_view(&self) -> Result<KeyboardView, AppError> {
        let lighting = self.lighting();
        let brightness = Brightness::new(lighting.brightness).map_err(ApplyError::Brightness)?;
        Ok(KeyboardView::new(&KeyboardState {
            brightness,
            colour: lighting.colour,
            touchpad_on: self.touchpad_on(),
            logo_on: self.logo_on,
            vapor_light_on: self.vapor_light_on(),
        }))
    }

    /// Whether the touchpad is on, as Windows has it, or `None` if that
    /// can't be read.
    #[must_use]
    pub fn touchpad_on(&self) -> Option<bool> {
        self.read_touchpad().ok()
    }

    /// Whether the app last painted the touchpad key red, or `None` if the
    /// last paint failed or none was sent.
    #[must_use]
    pub fn touchpad_key_red(&self) -> Option<bool> {
        self.key_red.map(|red| red.touchpad)
    }

    /// Whether the touchpad is on, as Windows has it.
    ///
    /// # Errors
    ///
    /// [`AppError::Touchpad`] if the registry can't be read or holds an
    /// unknown value.
    pub fn read_touchpad(&self) -> Result<bool, AppError> {
        Ok(touchpad_on(&self.machine.registry)?)
    }

    /// The lid logo state last read or set, or `None` if the model has no
    /// logo or it could not be read.
    #[must_use]
    pub fn logo_on(&self) -> Option<bool> {
        self.logo_on
    }

    /// The saved vapor light switch, or `None` if the model has no light.
    #[must_use]
    pub fn vapor_light_on(&self) -> Option<bool> {
        self.model.vapor_light.map(|_| self.lighting().vapor_light)
    }
}

/// A controller temperature in °C.
fn celsius(cpu: Option<Celsius>) -> Option<u32> {
    cpu.map(|celsius| u32::from(celsius.0))
}
