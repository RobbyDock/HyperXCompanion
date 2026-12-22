//! The Instant Pair receiver takes up to three devices, for example a mouse and a headset. Each
//! has a slot, and packets carry its number.

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use hidapi::HidError;

use super::{
    models::{self, HP},
    port::Port,
    profile::REPORT_SIZE,
    search::Candidate,
    HeadsetState,
};

const PRODUCT: u16 = 0x01BF;
const USAGE: (u16, u16) = (0xFF90, 0xFF00);
const PACKET_SIZE: usize = 64;
const ANSWER_WAIT: Duration = Duration::from_secs(1);

/// The number sits in the top two bits of the second byte. The receiver itself is 0.
const SLOT_SHIFT: u8 = 6;
const CODE_BITS: u8 = 0x3F;

const ASK_SLOTS: [u8; 2] = [0x70, 0x02];
const SLOTS: [u8; 2] = [0x71, 0x02];
const FIRST_SLOT_AT: usize = 3;
const SLOT_SIZE: usize = 8;
const SLOT_COUNT: u8 = 3;
/// Something connected or disconnected.
const SLOT_CHANGED: [u8; 2] = [0xFB, 0x14];
const CONNECTED: u8 = 1;

/// The same for a headset with its own dongle.
const ASK_ONLINE: [u8; 2] = [0x52, 0x01];
const ONLINE: [u8; 2] = [0x53, 0x01];
const ONLINE_CHANGED: [u8; 2] = [0xFB, 0x0A];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Slot {
    number: u8,
    connected: bool,
    vendor: u16,
    product: u16,
}

impl Slot {
    fn headset(&self) -> Option<&'static models::Paired> {
        models::paired(self.product).filter(|_| self.vendor == HP)
    }
}

pub fn is_receiver(vendor: u16, product: u16) -> bool {
    (vendor, product) == (HP, PRODUCT)
}

pub fn takes_commands(usage: (u16, u16)) -> bool {
    // Not every system knows the usage.
    usage.0 == 0 || usage == USAGE
}

/// The headset in use, or else any that is paired.
pub fn find_headset(port: Box<dyn Port>) -> Result<Option<Candidate>, HidError> {
    let slots = ask_slots(port.as_ref())?;
    let headsets = || slots.iter().filter(|slot| slot.headset().is_some());
    let Some(slot) = headsets()
        .find(|slot| slot.connected)
        .or_else(|| headsets().next())
    else {
        return Ok(None);
    };
    Ok(slot.headset().map(|paired| Candidate {
        port: Box::new(SlotPort {
            port,
            slot: *slot,
            connected: Cell::new(slot.connected),
        }) as Box<dyn Port>,
        profile: paired.profile,
        state: HeadsetState::new(slot.vendor, slot.product, Some(paired.name.to_string())),
    }))
}

fn ask_slots(port: &dyn Port) -> Result<Vec<Slot>, HidError> {
    port.write(&question())?;
    let until = Instant::now() + ANSWER_WAIT;
    let mut report = [0; REPORT_SIZE];
    loop {
        let wait = until.saturating_duration_since(Instant::now());
        if port.read(&mut report, wait.as_millis() as i32)? == 0 {
            return Ok(Vec::new());
        }
        if report.starts_with(&SLOTS) {
            return Ok(slots_in(&report));
        }
    }
}

fn question() -> [u8; PACKET_SIZE] {
    let mut packet = [0; PACKET_SIZE];
    packet[..ASK_SLOTS.len()].copy_from_slice(&ASK_SLOTS);
    packet
}

fn slots_in(report: &[u8]) -> Vec<Slot> {
    let (entries, _) = report[FIRST_SLOT_AT..].as_chunks::<SLOT_SIZE>();
    (1..=SLOT_COUNT)
        .zip(entries)
        .map(|(number, entry)| Slot {
            number,
            connected: entry[1] == CONNECTED,
            vendor: u16::from_le_bytes([entry[2], entry[3]]),
            product: u16::from_le_bytes([entry[4], entry[5]]),
        })
        .collect()
}

/// `None` if the report is about something else.
fn change_in(report: &[u8]) -> Option<Slot> {
    let [kind, code, ..] = *report else {
        return None;
    };
    ([kind, code & CODE_BITS] == SLOT_CHANGED).then(|| Slot {
        number: code >> SLOT_SHIFT,
        connected: report[3] == CONNECTED,
        vendor: u16::from_le_bytes([report[4], report[5]]),
        product: u16::from_le_bytes([report[6], report[7]]),
    })
}

/// One slot, looking like a dongle of its own.
struct SlotPort {
    port: Box<dyn Port>,
    slot: Slot,
    connected: Cell<bool>,
}

impl SlotPort {
    fn addressed(&self, packet: &[u8]) -> Vec<u8> {
        let mut packet = packet.to_vec();
        packet[1] = packet[1] & CODE_BITS | self.slot.number << SLOT_SHIFT;
        packet
    }

    /// Returns whether the report is for this headset. Fails if another headset took over, so
    /// that the search starts again.
    fn translate(&self, report: &mut [u8]) -> Result<bool, HidError> {
        let slots = if report.starts_with(&SLOTS) {
            slots_in(report)
        } else if let Some(slot) = change_in(report) {
            vec![slot]
        } else {
            let own = report[1] >> SLOT_SHIFT == self.slot.number;
            report[1] &= CODE_BITS;
            return Ok(own);
        };
        let own = slots.iter().find(|slot| slot.number == self.slot.number);
        if let Some(slot) = own {
            let same = (slot.vendor, slot.product) == (self.slot.vendor, self.slot.product);
            self.connected.set(slot.connected && same);
        }
        let other = |slot: &Slot| {
            slot.connected
                && slot.headset().is_some()
                && (slot.number, slot.product) != (self.slot.number, self.slot.product)
        };
        if !self.connected.get() && slots.iter().any(other) {
            return Err(HidError::HidApiError {
                message: "another headset connected".to_string(),
            });
        }
        let head = if report.starts_with(&SLOTS) {
            ONLINE
        } else {
            ONLINE_CHANGED
        };
        report.fill(0);
        report[..2].copy_from_slice(&head);
        report[2] = u8::from(self.connected.get());
        Ok(own.is_some())
    }
}

impl Port for SlotPort {
    fn write(&self, packet: &[u8]) -> Result<usize, HidError> {
        if packet.starts_with(&ASK_ONLINE) {
            return self.port.write(&question());
        }
        self.port.write(&self.addressed(packet))
    }

    fn read(&self, buffer: &mut [u8], milliseconds: i32) -> Result<usize, HidError> {
        let until = Instant::now() + Duration::from_millis(milliseconds.max(0) as u64);
        loop {
            let wait = until.saturating_duration_since(Instant::now());
            let length = self.port.read(buffer, wait.as_millis() as i32)?;
            if length == 0 || self.translate(buffer)? {
                return Ok(length);
            }
        }
    }

    fn write_feature(&self, packet: &[u8]) -> Result<(), HidError> {
        self.port.write_feature(&self.addressed(packet))
    }

    fn read_feature(&self, buffer: &mut [u8]) -> Result<usize, HidError> {
        self.port.read_feature(buffer)
    }

    fn read_input(&self, buffer: &mut [u8]) -> Result<usize, HidError> {
        self.port.read_input(buffer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headset::{fake::FakeHeadset, usb::UsbHeadset, Headset, HeadsetError, Update};

    const MOUSE: u16 = 0x0ABD;
    const THREE_S: u16 = 0x05BE;
    const FLIGHT_2: u16 = 0x0BC1;

    /// Product and status of each slot.
    fn list(slots: [(u16, u8); 3]) -> Vec<u8> {
        let mut report = vec![SLOTS[0], SLOTS[1], 0];
        for (product, status) in slots {
            report.extend([2, status]);
            report.extend(HP.to_le_bytes());
            report.extend(product.to_le_bytes());
            report.extend([0, 1]);
        }
        report
    }

    fn change(number: u8, product: u16, connected: bool) -> Vec<u8> {
        let mut report = vec![SLOT_CHANGED[0], SLOT_CHANGED[1] | number << SLOT_SHIFT, 0];
        report.push(u8::from(connected));
        report.extend(HP.to_le_bytes());
        report.extend(product.to_le_bytes());
        report
    }

    fn receiver(slots: [(u16, u8); 3]) -> FakeHeadset {
        let fake = FakeHeadset::default();
        fake.on_write(move |packet| match packet {
            [0x70, 0x02, ..] => vec![list(slots)],
            // The mouse is at 50 percent, the headset in the second slot at 80
            [0x50, 0x82, ..] => vec![vec![0x51, 0x42, 50, 0], vec![0x51, 0x82, 80, 1]],
            [0x60, 0x82, ..] => vec![vec![0x61, 0x82, 0, 0, 0, 0, 0, 0, 1]],
            _ => vec![],
        });
        fake
    }

    fn open(fake: &FakeHeadset) -> UsbHeadset {
        let found = find_headset(Box::new(fake.clone())).unwrap().unwrap();
        UsbHeadset::new(found.port, found.profile, found.state)
    }

    #[test]
    fn talks_only_to_the_slot_of_the_headset() {
        let fake = receiver([(MOUSE, 1), (THREE_S, 1), (0, 2)]);
        let mut headset = open(&fake);
        headset.read_all().unwrap();
        let state = headset.state();
        assert_eq!(state.name.as_deref(), Some("HyperX Cloud III S Wireless"));
        assert_eq!(state.online, Some(true));
        assert_eq!(state.battery, Some(80));
        assert_eq!(state.side_tone, Some(true));

        headset.change(&Update::SideTone(false)).unwrap();
        let last = fake.written().pop().unwrap();
        assert_eq!(last[..2], [0x60, 0x81]);
        assert_eq!(last[2..14], [0; 12]);
        let to_mouse = |packet: &Vec<u8>| packet[1] >> SLOT_SHIFT == 1;
        assert!(!fake.written().iter().any(to_mouse));
    }

    #[test]
    fn a_connected_headset_wins() {
        let fake = receiver([(THREE_S, 0), (FLIGHT_2, 1), (0, 2)]);
        assert_eq!(open(&fake).state().product, FLIGHT_2);
        let fake = receiver([(MOUSE, 1), (THREE_S, 0), (0, 2)]);
        let mut headset = open(&fake);
        headset.read_all().unwrap();
        assert_eq!(headset.state().online, Some(false));
    }

    #[test]
    fn mice_alone_are_no_headset() {
        let fake = receiver([(MOUSE, 1), (0, 2), (0, 2)]);
        assert!(find_headset(Box::new(fake)).unwrap().is_none());
        assert!(find_headset(Box::new(FakeHeadset::default()))
            .unwrap()
            .is_none());
    }

    #[test]
    fn follows_the_headset_but_not_the_mouse() {
        let fake = receiver([(MOUSE, 1), (THREE_S, 1), (0, 2)]);
        let mut headset = open(&fake);
        headset.read_all().unwrap();

        fake.report(&change(1, MOUSE, false));
        headset.listen(Duration::ZERO).unwrap();
        assert_eq!(headset.state().online, Some(true));

        fake.report(&change(2, THREE_S, false));
        headset.listen(Duration::ZERO).unwrap();
        assert_eq!(headset.state().online, Some(false));

        fake.report(&change(2, THREE_S, true));
        headset.listen(Duration::ZERO).unwrap();
        assert_eq!(headset.state().online, Some(true));
        assert_eq!(headset.power_ons(), Some(2));
    }

    #[test]
    fn another_headset_can_take_over() {
        let fake = receiver([(FLIGHT_2, 0), (THREE_S, 0), (0, 2)]);
        let mut headset = open(&fake);
        headset.read_all().unwrap();
        fake.report(&change(2, THREE_S, true));
        let result = headset.listen(Duration::ZERO);
        assert!(matches!(result, Err(HeadsetError::Usb(_))));
    }
}
