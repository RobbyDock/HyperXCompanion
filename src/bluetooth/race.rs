//! Small client for RACE, the vendor protocol of Airoha chips, over BlueZ GATT.
//!
//! Stick to one session. Each new subscription opens another one on the chip, and after
//! enough of them it stops answering.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use dbus::{
    arg::{PropMap, RefArg, Variant},
    blocking::{stdintf::org_freedesktop_dbus::PropertiesPropertiesChanged, Connection},
    message::MatchRule,
    Path,
};

const SEND_UUID: &str = "43484152-2dab-3241-6972-6f6861424c45";
const RECEIVE_UUID: &str = "43484152-2dab-3141-6972-6f6861424c45";
const CHARACTERISTIC: &str = "org.bluez.GattCharacteristic1";

const START: u8 = 0x05;
const REQUEST: u8 = 0x5A;
const ANSWER: u8 = 0x5B;
/// Some commands send their data separately, after the answer.
const FOLLOW_UP: u8 = 0x5D;

const BUS_WAIT: Duration = Duration::from_secs(2);
const ANSWER_WAIT: Duration = Duration::from_millis(800);
/// The headset greets every new session. Wait that out.
const GREETING: Duration = Duration::from_millis(600);
const STEP: Duration = Duration::from_millis(50);

/// Start byte, kind, length of opcode and payload, opcode, payload.
pub fn request_packet(opcode: u16, payload: &[u8]) -> Vec<u8> {
    let length = (payload.len() + 2) as u16;
    [
        &[START, REQUEST][..],
        &length.to_le_bytes(),
        &opcode.to_le_bytes(),
        payload,
    ]
    .concat()
}

/// Kind, opcode and body. A truncated frame has a shorter body.
fn split_frame(frame: &[u8]) -> Option<(u8, u16, &[u8])> {
    if frame.len() < 6 || frame[0] != START {
        return None;
    }
    let body_length = u16::from_le_bytes([frame[2], frame[3]]).saturating_sub(2) as usize;
    let end = frame.len().min(6 + body_length);
    Some((
        frame[1],
        u16::from_le_bytes([frame[4], frame[5]]),
        &frame[6..end],
    ))
}

fn failure(name: &str, text: &str) -> dbus::Error {
    dbus::Error::new_custom(format!("com.hyperxcompanion.{name}"), text)
}

pub struct AirohaSession {
    bus: Connection,
    send_path: Path<'static>,
    receive_path: Path<'static>,
    received: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl AirohaSession {
    pub fn open(device: &str) -> Result<Self, dbus::Error> {
        let bus = Connection::new_system()?;
        let (send_path, receive_path) = characteristics(&bus, device)?;
        let received = Arc::new(Mutex::new(Vec::new()));
        let inbox = Arc::clone(&received);
        let changes = MatchRule::new_signal("org.freedesktop.DBus.Properties", "PropertiesChanged")
            .with_path(receive_path.clone());
        bus.add_match(changes, move |change: PropertiesPropertiesChanged, _, _| {
            let value = change.changed_properties.get("Value");
            if let Some(bytes) = value.and_then(|Variant(value)| bytes_of(value.as_ref())) {
                inbox.lock().unwrap().push(bytes);
            }
            true
        })?;
        bus.with_proxy("org.bluez", &receive_path, BUS_WAIT)
            .method_call::<(), _, _, _>(CHARACTERISTIC, "StartNotify", ())?;
        let session = Self {
            bus,
            send_path,
            receive_path,
            received,
        };
        let greeted = Instant::now() + GREETING;
        while Instant::now() < greeted {
            session.bus.process(STEP)?;
        }
        session.received.lock().unwrap().clear();
        Ok(session)
    }

    pub fn request(&self, opcode: u16, payload: &[u8]) -> Result<Vec<u8>, dbus::Error> {
        self.exchange(opcode, payload, ANSWER)
    }

    /// For commands that send data after the answer. Times out if refused.
    pub fn request_follow_up(&self, opcode: u16, payload: &[u8]) -> Result<Vec<u8>, dbus::Error> {
        self.exchange(opcode, payload, FOLLOW_UP)
    }

    fn exchange(&self, opcode: u16, payload: &[u8], kind: u8) -> Result<Vec<u8>, dbus::Error> {
        self.bus
            .with_proxy("org.bluez", &self.send_path, BUS_WAIT)
            .method_call::<(), _, _, _>(
                CHARACTERISTIC,
                "WriteValue",
                (request_packet(opcode, payload), PropMap::new()),
            )?;
        let give_up = Instant::now() + ANSWER_WAIT;
        while Instant::now() < give_up {
            self.bus.process(STEP)?;
            let mut received = self.received.lock().unwrap();
            let wanted = |frame: &Vec<u8>| {
                split_frame(frame).is_some_and(|(found, echo, _)| found == kind && echo == opcode)
            };
            if let Some(at) = received.iter().position(wanted) {
                let frame = received.remove(at);
                return Ok(split_frame(&frame).map_or(Vec::new(), |(_, _, body)| body.to_vec()));
            }
        }
        Err(failure(
            "RaceTimeout",
            &format!("no answer to request 0x{opcode:04x}"),
        ))
    }
}

impl Drop for AirohaSession {
    fn drop(&mut self) {
        let receiver =
            self.bus
                .with_proxy("org.bluez", &self.receive_path, Duration::from_millis(500));
        let _ = receiver.method_call::<(), _, _, _>(CHARACTERISTIC, "StopNotify", ());
    }
}

fn characteristics(
    bus: &Connection,
    device: &str,
) -> Result<(Path<'static>, Path<'static>), dbus::Error> {
    let (mut send, mut receive) = (None, None);
    let objects = super::bluez_objects(bus)?;
    let ours = objects
        .into_iter()
        .filter(|(path, _)| path.to_string().starts_with(device));
    for (path, interfaces) in ours {
        let uuid = interfaces
            .get(CHARACTERISTIC)
            .and_then(|properties| properties.get("UUID"))
            .and_then(|uuid| uuid.0.as_str())
            .map(str::to_lowercase);
        match uuid.as_deref() {
            Some(SEND_UUID) => send = Some(path),
            Some(RECEIVE_UUID) => receive = Some(path),
            _ => {}
        }
    }
    send.zip(receive).ok_or_else(|| {
        failure(
            "NoControlService",
            "The headset has no Airoha control service",
        )
    })
}

fn bytes_of(value: &dyn RefArg) -> Option<Vec<u8>> {
    value
        .as_iter()?
        .map(|item| item.as_u64().map(|byte| byte as u8))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_has_the_documented_layout() {
        assert_eq!(
            request_packet(0x0CD6, &[0]),
            [0x05, 0x5A, 3, 0, 0xD6, 0x0C, 0]
        );
    }

    #[test]
    fn notified_values_are_read_as_bytes() {
        assert_eq!(
            bytes_of(&vec![0x05u8, 0x5B, 0xFF]),
            Some(vec![0x05, 0x5B, 0xFF])
        );
        assert_eq!(bytes_of(&Vec::<u8>::new()), Some(Vec::new()));
        assert_eq!(bytes_of(&String::from("not bytes")), None);
    }

    #[test]
    fn a_frame_splits_into_kind_opcode_and_body() {
        let battery = [0x05, FOLLOW_UP, 5, 0, 0xD6, 0x0C, 0, 0, 83, 99];
        assert_eq!(
            split_frame(&battery),
            Some((FOLLOW_UP, 0x0CD6, &[0, 0, 83][..]))
        );
        assert_eq!(split_frame(&battery[..8]).unwrap().2, [0, 0]);
        assert!(split_frame(&battery[..5]).is_none());
        assert!(split_frame(&[0x15, 0x5B, 2, 0, 1, 2]).is_none());
    }
}
