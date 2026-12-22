//! [`models`] has a table per headset, [`usb`] does the talking and [`search`] finds what is
//! plugged in. The packets are documented in `docs/PROTOCOL.md`.

#[cfg(test)]
pub(crate) mod fake;
pub mod models;
pub mod port;
pub mod profile;
mod receiver;
pub mod search;
mod state;
#[cfg(test)]
mod tests;
pub mod usb;

use std::{fmt, time::Duration};

use hidapi::HidError;

pub use profile::Rhythm;
pub use search::find;
pub use state::{Abilities, HeadsetState, Power, Setting, Update};

/// Headsets need a short break after each packet.
pub const PACKET_GAP: Duration = Duration::from_millis(50);

pub trait Headset {
    fn state(&self) -> &HeadsetState;
    fn state_mut(&mut self) -> &mut HeadsetState;

    fn rhythm(&self) -> Rhythm;

    fn read_all(&mut self) -> Result<(), HeadsetError>;

    /// Collects announcements for up to `patience`.
    fn listen(&mut self, _patience: Duration) -> Result<Heard, HeadsetError> {
        Ok(Heard::Nothing)
    }

    fn change(&mut self, _update: &Update) -> Result<(), String> {
        Err("Settings cannot be changed over this connection".to_string())
    }

    /// In dB, lowest band first.
    fn send_equalizer(&mut self, _gains: &[f32]) -> Result<(), String> {
        Err("This headset has no equalizer".to_string())
    }

    /// How often the headset turned on so far. `None` if it can't tell.
    fn power_ons(&self) -> Option<u32> {
        None
    }

    /// Whether a full read got nothing but the on/off state.
    fn answers_nothing(&self) -> bool {
        false
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard {
    Nothing,
    Changes,
    /// It just turned on, so forget everything known so far.
    CameOn,
}

pub enum HeadsetError {
    Usb(HidError),
    NotFound,
    Silent,
}

impl fmt::Display for HeadsetError {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Usb(error) => write!(formatter, "USB error: {error:?}"),
            Self::NotFound => formatter.write_str("No supported headset is plugged in."),
            Self::Silent => formatter.write_str("The headset did not answer."),
        }
    }
}

impl fmt::Debug for HeadsetError {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, formatter)
    }
}

impl From<HidError> for HeadsetError {
    fn from(error: HidError) -> Self {
        Self::Usb(error)
    }
}
