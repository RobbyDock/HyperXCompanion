//! Equalizer presets.

use std::ops::RangeInclusive;

pub mod presets;
pub mod session;

/// 32 Hz to 16 kHz, one per octave.
pub const BANDS: usize = 10;
/// In dB.
pub const GAIN: RangeInclusive<f32> = -12.0..=12.0;
