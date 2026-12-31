//! The refresh rates the laptop's own panel offers at its current resolution,
//! and switching between them.

use std::io;

use platform::{Display, DisplayApi, DisplayMode, ModeLife, OutputTechnology};

/// A refresh rate, in Hz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct RefreshRate(pub u32);

/// Why the refresh rates could not be read.
#[derive(Debug, thiserror::Error)]
pub enum DisplayError {
    /// Windows could not list the displays.
    #[error("could not read the displays: {0}")]
    Query(io::Error),
    /// No active display is the laptop's own panel, or two count as it
    /// (ticket 282).
    #[error("the laptop's own panel is not active, or two displays count as it")]
    NoInternalPanel,
    /// The panel does not offer this rate at its current resolution.
    #[error("the panel does not offer {} Hz at its current resolution", .0.0)]
    Unsupported(RefreshRate),
    /// Windows did not switch the panel to the rate.
    #[error("could not set the refresh rate: {0}")]
    Set(io::Error),
}

impl DisplayError {
    /// Whether the same set may work a few seconds later: Windows refused
    /// it or could not list the displays. A rate the panel does not offer,
    /// or no active panel, stays so.
    #[must_use]
    pub fn may_work_later(&self) -> bool {
        matches!(self, Self::Set(_) | Self::Query(_))
    }
}

/// The rates the panel offers at its current resolution, lowest first.
/// External monitors are never looked at.
///
/// # Errors
///
/// See [`DisplayError`].
pub fn refresh_rates(api: &impl DisplayApi) -> Result<Vec<RefreshRate>, DisplayError> {
    let displays = api.displays().map_err(DisplayError::Query)?;
    let panel = internal_panel(&displays).ok_or(DisplayError::NoInternalPanel)?;
    Ok(rates_at_current_resolution(panel))
}

/// Whether Windows lists the displays and none of them is the laptop's own
/// panel, such as with the lid closed and a monitor in use: the panel is
/// then no active display. `false` if the list can't be read, or two
/// displays count as the panel (ticket 310).
#[must_use]
pub fn panel_inactive(api: &impl DisplayApi) -> bool {
    api.displays().is_ok_and(|displays| {
        !displays
            .iter()
            .any(|display| display.technology == OutputTechnology::Internal)
    })
}

/// The panel's current rate.
///
/// # Errors
///
/// See [`DisplayError`].
pub fn current_rate(api: &impl DisplayApi) -> Result<RefreshRate, DisplayError> {
    let displays = api.displays().map_err(DisplayError::Query)?;
    let panel = internal_panel(&displays).ok_or(DisplayError::NoInternalPanel)?;
    Ok(RefreshRate(panel.current.hz))
}

/// The rate Windows has saved for the panel, which a restart starts at.
/// `None` if there is none, or it is not one the panel offers at its
/// current resolution, as nothing else can be put back.
pub(crate) fn saved_rate(api: &impl DisplayApi) -> Option<RefreshRate> {
    let displays = api.displays().ok()?;
    let panel = internal_panel(&displays)?;
    let saved = api.saved_mode(&panel.name)?;
    let rate = RefreshRate(saved.hz);
    let same_size = (saved.width, saved.height) == (panel.current.width, panel.current.height);
    (same_size && rates_at_current_resolution(panel).contains(&rate)).then_some(rate)
}

/// Switches the panel to `rate` and keeps its resolution, also after a
/// restart. A rate the panel does not offer is refused before Windows is
/// asked.
///
/// # Errors
///
/// See [`DisplayError`].
pub fn set_refresh_rate(api: &mut impl DisplayApi, rate: RefreshRate) -> Result<(), DisplayError> {
    set_rate(api, rate, ModeLife::Saved)
}

/// As [`set_refresh_rate`], for as long as `life` says.
pub(crate) fn set_rate(
    api: &mut impl DisplayApi,
    rate: RefreshRate,
    life: ModeLife,
) -> Result<(), DisplayError> {
    let displays = api.displays().map_err(DisplayError::Query)?;
    let panel = internal_panel(&displays).ok_or(DisplayError::NoInternalPanel)?;
    if !rates_at_current_resolution(panel).contains(&rate) {
        return Err(DisplayError::Unsupported(rate));
    }
    let mode = DisplayMode {
        hz: rate.0,
        ..panel.current
    };
    api.set_mode(&panel.name, mode, life)
        .map_err(DisplayError::Set)
}

/// The panel's rates at its current resolution, each once, lowest first.
fn rates_at_current_resolution(panel: &Display) -> Vec<RefreshRate> {
    let mut rates: Vec<RefreshRate> = panel
        .modes
        .iter()
        .filter(|mode| (mode.width, mode.height) == (panel.current.width, panel.current.height))
        .map(|mode| RefreshRate(mode.hz))
        .collect();
    rates.sort_unstable();
    rates.dedup();
    rates
}

/// The laptop's own panel, picked by how it is connected (or by its EDID
/// id, see `platform::WindowsDisplays`). `None` if two displays count as
/// it, such as a monitor with the panel's EDID ids: which one is the
/// laptop's is not known, so nothing is set (ticket 282).
pub(crate) fn internal_panel(displays: &[Display]) -> Option<&Display> {
    let mut internal = displays
        .iter()
        .filter(|display| display.technology == OutputTechnology::Internal);
    let panel = internal.next()?;
    internal.next().is_none().then_some(panel)
}
