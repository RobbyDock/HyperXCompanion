//! Fallback for headsets paired over Bluetooth, without the dongle.
//!
//! Read only. The chip accepts changes but loses them on reconnect.

mod race;

use std::{collections::HashMap, time::Duration};

use dbus::{
    arg::{PropMap, RefArg},
    blocking::Connection,
    Path,
};

use crate::headset::{Headset, HeadsetError, HeadsetState, Rhythm};
use race::AirohaSession;

const BUS_WAIT: Duration = Duration::from_secs(2);
/// The payload is the module number of the setting.
const READ_SETTING: u16 = 0x2C83;
const IDLE_OFF_MODULE: u16 = 1;
const VOICE_PROMPT_MODULE: u16 = 6;
/// The level comes after the answer, as `[status, role, level]`.
const READ_BATTERY: u16 = 0x0CD6;
/// The headset, not a second earbud.
const HEADSET_ROLE: u8 = 0;

pub struct BluetoothDevice {
    path: Path<'static>,
    state: HeadsetState,
    settings: ChipSettings,
    /// Keep this open. The chip stops answering after too many new sessions.
    session: Option<AirohaSession>,
}

impl BluetoothDevice {
    pub fn find() -> Result<Option<Self>, dbus::Error> {
        let Some((path, name)) = connected_hyperx(&Connection::new_system()?)? else {
            return Ok(None);
        };
        let mut device = Self::new(path, name);
        // No battery until the next read.
        device.read_chip();
        Ok(Some(device))
    }

    fn new(path: Path<'static>, name: Option<String>) -> Self {
        let mut state = HeadsetState::new(0, 0, name);
        state.online = Some(true);
        Self {
            path,
            state,
            settings: ChipSettings::default(),
            session: None,
        }
    }

    /// Returns whether the chip answered.
    fn read_chip(&mut self) -> bool {
        if self.session.is_none() {
            self.session = AirohaSession::open(&self.path.to_string()).ok();
        }
        let Some(session) = &self.session else {
            return false;
        };
        let level = battery(session);
        if level.is_some() && self.settings.is_empty() {
            self.settings = ChipSettings::read(session);
        }
        self.show(level);
        level.is_some()
    }

    /// Values that were never read stay empty, which hides them in the panel.
    fn show(&mut self, battery: Option<u8>) {
        self.state.battery = battery.or(self.state.battery);
        self.state.voice_prompts = self.settings.voice_prompts;
        self.state.idle_off = self.settings.idle_off();
    }
}

impl Headset for BluetoothDevice {
    fn state(&self) -> &HeadsetState {
        &self.state
    }

    fn state_mut(&mut self) -> &mut HeadsetState {
        &mut self.state
    }

    fn rhythm(&self) -> Rhythm {
        Rhythm::EachRound
    }

    fn read_all(&mut self) -> Result<(), HeadsetError> {
        let connected = self.session.is_some() || {
            let found = Connection::new_system().and_then(|bus| connected_hyperx(&bus));
            found.ok().flatten().is_some_and(|(path, name)| {
                self.path = path;
                self.state.name = name;
                true
            })
        };
        let answered = connected && self.read_chip();
        if !answered {
            self.session = None;
        }
        self.state.online = Some(answered);
        answered.then_some(()).ok_or(HeadsetError::NotFound)
    }
}

fn battery(session: &AirohaSession) -> Option<u8> {
    let body = session
        .request_follow_up(READ_BATTERY, &[HEADSET_ROLE])
        .ok()?;
    battery_in(&body)
}

fn battery_in(body: &[u8]) -> Option<u8> {
    match body {
        [0, _, level, ..] if *level <= 100 => Some(*level),
        _ => None,
    }
}

#[derive(Debug, Default, Clone, Copy)]
struct ChipSettings {
    voice_prompts: Option<bool>,
    idle_off_enabled: Option<bool>,
    idle_off_minutes: Option<u16>,
}

impl ChipSettings {
    fn read(session: &AirohaSession) -> Self {
        let mut settings = Self::default();
        for module in [VOICE_PROMPT_MODULE, IDLE_OFF_MODULE] {
            if let Ok(body) = session.request(READ_SETTING, &module.to_le_bytes()) {
                settings.take(&body);
            }
        }
        settings
    }

    /// `[status, module, value, ...]`. Two-byte values have the low byte first.
    fn take(&mut self, body: &[u8]) {
        let [0, module @ ..] = body else { return };
        let word = |at: usize| Some(u16::from_le_bytes([*module.get(at)?, *module.get(at + 1)?]));
        let (Some(id), Some(value)) = (word(0), word(2)) else {
            return;
        };
        match id {
            VOICE_PROMPT_MODULE => self.voice_prompts = Some(value != 0),
            // Minutes come after the on/off byte.
            IDLE_OFF_MODULE => {
                if let Some(minutes) = word(4) {
                    self.idle_off_enabled = Some(value != 0);
                    self.idle_off_minutes = Some(minutes);
                }
            }
            _ => {}
        }
    }

    fn is_empty(&self) -> bool {
        self.voice_prompts.is_none()
            && self.idle_off_enabled.is_none()
            && self.idle_off_minutes.is_none()
    }

    /// Zero when switched off.
    fn idle_off(&self) -> Option<Duration> {
        let minutes = self.idle_off_minutes?;
        let on = self.idle_off_enabled != Some(false);
        Some(Duration::from_secs(if on {
            minutes as u64 * 60
        } else {
            0
        }))
    }
}

type BluezObjects = HashMap<Path<'static>, HashMap<String, PropMap>>;

fn bluez_objects(bus: &Connection) -> Result<BluezObjects, dbus::Error> {
    let bluez = bus.with_proxy("org.bluez", "/", BUS_WAIT);
    let manager = "org.freedesktop.DBus.ObjectManager";
    let (objects,) = bluez.method_call(manager, "GetManagedObjects", ())?;
    Ok(objects)
}

type Found = (Path<'static>, Option<String>);

fn connected_hyperx(bus: &Connection) -> Result<Option<Found>, dbus::Error> {
    for (path, interfaces) in bluez_objects(bus)? {
        let Some(device) = interfaces.get("org.bluez.Device1") else {
            continue;
        };
        let connected = device
            .get("Connected")
            .and_then(|value| value.0.as_any().downcast_ref::<bool>().copied())
            == Some(true);
        let name = device
            .get("Name")
            .or_else(|| device.get("Alias"))
            .and_then(|value| value.0.as_str().map(str::to_string));
        if connected && name.as_deref().is_some_and(|name| name.contains("HyperX")) {
            return Ok(Some((path, name)));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_after(answers: &[&[u8]]) -> HeadsetState {
        let mut settings = ChipSettings::default();
        for answer in answers {
            settings.take(answer);
        }
        let name = Some("HyperX Cloud III S".to_string());
        let mut device = BluetoothDevice::new(Path::from("/org/bluez/hci0/dev_0"), name);
        device.settings = settings;
        device.show(Some(83));
        device.state
    }

    #[test]
    fn settings_come_from_the_answers() {
        let state = state_after(&[&[0, 6, 0, 0xFF, 0xFF], &[0, 1, 0, 1, 0, 20, 0]]);
        assert_eq!(state.battery, Some(83));
        assert_eq!(state.voice_prompts, Some(true));
        assert_eq!(state.idle_off, Some(Duration::from_secs(20 * 60)));
        assert!(!state.can.voice_prompts, "Bluetooth only reads");
    }

    #[test]
    fn a_switched_off_shutdown_shows_as_never() {
        let state = state_after(&[&[0, 1, 0, 0, 0, 20, 0]]);
        assert_eq!(state.idle_off, Some(Duration::ZERO));
    }

    #[test]
    fn failed_and_short_answers_are_ignored() {
        let state = state_after(&[&[1, 6, 0, 1, 0], &[0, 6, 0], &[0, 1, 0, 1, 0, 20], &[]]);
        assert_eq!(state.voice_prompts, None);
        assert_eq!(state.idle_off, None);
        assert_eq!(battery_in(&[0, 0, 83]), Some(83));
        assert_eq!(battery_in(&[0, 0, 101]), None);
        assert_eq!(battery_in(&[1, 0, 83]), None);
        assert_eq!(battery_in(&[0, 0]), None);
    }
}
