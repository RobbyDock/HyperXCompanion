//! "Start with Windows": the Run entry and the switch in Startup Apps.

use std::io;

use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_BINARY};
use winreg::{RegKey, RegValue};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const ENTRY: &str = "HyperXCompanion";
/// First byte of StartupApproved, as Windows writes it.
const SWITCHED_ON: u8 = 0x02;
const SWITCHED_OFF: u8 = 0x03;

fn key(path: &str, access: u32) -> io::Result<RegKey> {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(path, access)
}

fn key_for_writing(path: &str) -> io::Result<RegKey> {
    let (key, _) =
        RegKey::predef(HKEY_CURRENT_USER).create_subkey_with_flags(path, KEY_SET_VALUE)?;
    Ok(key)
}

fn command() -> io::Result<String> {
    Ok(format!("\"{}\"", std::env::current_exe()?.display()))
}

fn listed_command() -> Option<String> {
    key(RUN, KEY_READ).ok()?.get_value::<String, _>(ENTRY).ok()
}

/// `None` if Windows has not stored one.
fn switch() -> Option<bool> {
    let value = key(APPROVED, KEY_READ).ok()?.get_raw_value(ENTRY).ok()?;
    match value.bytes.first() {
        Some(&SWITCHED_ON) => Some(true),
        Some(&SWITCHED_OFF) => Some(false),
        _ => None,
    }
}

fn set_switch(on: bool) -> io::Result<()> {
    let mut bytes = vec![0; 12];
    bytes[0] = if on { SWITCHED_ON } else { SWITCHED_OFF };
    let value = RegValue {
        vtype: REG_BINARY,
        bytes: bytes.into(),
    };
    key_for_writing(APPROVED)?.set_raw_value(ENTRY, &value)
}

/// Turns it on at the first run. Later it only fixes the path if the app moved.
pub fn initialize() -> io::Result<()> {
    let listed = listed_command();
    let moved = || is_enabled() && command().ok() != listed;
    if listed.is_none() || moved() {
        set_enabled(true)?;
    }
    Ok(())
}

pub fn is_enabled() -> bool {
    listed_command().is_some() && switch() != Some(false)
}

/// Keeps the Run entry when off, so Startup Apps can turn it back on.
pub fn set_enabled(enabled: bool) -> io::Result<()> {
    key_for_writing(RUN)?.set_value(ENTRY, &command()?)?;
    set_switch(enabled)
}
