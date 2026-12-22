//! Reads and changes the settings of HyperX headsets.

use std::sync::OnceLock;

#[cfg(feature = "eq-support")]
pub mod eq;
pub mod headset;
pub mod monitor;
pub mod settings;
pub mod system;

#[cfg(target_os = "linux")]
pub mod bluetooth;
#[cfg(target_os = "linux")]
pub mod sound;
#[cfg(target_os = "linux")]
pub mod udev;

/// Always on in debug builds.
pub static LOG_TRAFFIC: OnceLock<bool> = OnceLock::new();

pub fn verbose() -> bool {
    cfg!(debug_assertions) || LOG_TRAFFIC.get().copied().unwrap_or(false)
}

/// `println!`, but only in verbose mode.
#[macro_export]
macro_rules! trace {
    ($($arguments:tt)*) => {
        if $crate::verbose() {
            println!($($arguments)*);
        }
    };
}
