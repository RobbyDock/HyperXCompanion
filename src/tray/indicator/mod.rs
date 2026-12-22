//! The tray icon and its menu.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(not(target_os = "linux"))]
mod native;
#[cfg(target_os = "windows")]
mod pin;

#[cfg(target_os = "linux")]
pub use linux::Indicator;
#[cfg(not(target_os = "linux"))]
pub use native::Indicator;

use super::{status::HeadsetStatus, theme::Theme};

pub struct Options {
    /// No colors for the battery.
    pub monochrome: bool,
    #[cfg(target_os = "linux")]
    pub follow_headset: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// At 100% scale.
#[cfg(not(target_os = "linux"))]
const GRID_PIXELS: f64 = if cfg!(target_os = "macos") {
    18.0
} else {
    16.0
};

#[derive(Clone, Copy, PartialEq)]
struct Appearance {
    state: HeadsetStatus,
    theme: Theme,
    pixels: u32,
}

#[cfg(not(target_os = "linux"))]
fn icon_pixels(size: f64, scale: f64) -> u32 {
    (size * scale).round() as u32
}
