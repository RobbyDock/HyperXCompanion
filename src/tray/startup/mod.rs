//! Start at login.

#[cfg(any(test, not(target_os = "windows")))]
mod entry_file;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(not(target_os = "windows"))]
use entry_file as system;
#[cfg(target_os = "windows")]
use windows as system;

pub use system::{is_enabled, set_enabled};

/// On by default. Debug builds skip this, so they don't replace the installed app.
pub fn initialize() {
    if !cfg!(debug_assertions) {
        if let Err(error) = system::initialize() {
            eprintln!("Could not set up auto-start: {error}");
        }
    }
}
