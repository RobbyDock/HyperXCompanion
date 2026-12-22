//! Describes a headset model as data.

use std::time::Duration;

use super::{Power, Setting, Update};

/// Longest packet of any model.
pub const REPORT_SIZE: usize = 256;

pub struct Profile {
    pub vendors: &'static [u16],
    pub products: &'static [u16],
    /// Usage page and usage of the command interface, if several look alike.
    pub usage: Option<(u16, u16)>,
    /// Try the interface before using it. Windows always does.
    pub test: bool,
    /// Which of `asks` to try it with.
    pub test_with: usize,
    /// Packets are padded with zeros to this length.
    pub size: usize,
    /// The bytes before the code, in a query and in a change.
    pub ask_head: &'static [u8],
    pub set_head: &'static [u8],
    /// Asked in this order.
    pub asks: &'static [Ask],
    pub sets: &'static [Set],
    pub editing: Editing,
    /// Sets an equalizer band.
    pub equalizer: Option<u8>,
    pub reports: &'static [Report],
    pub rhythm: Rhythm,
    /// Counts as on until it says otherwise.
    pub presumed_on: bool,
    pub transfer: Transfer,
}

impl Profile {
    /// Models start from this.
    pub const TYPICAL: Profile = Profile {
        vendors: &[super::models::HP],
        products: &[],
        usage: None,
        test: false,
        test_with: 0,
        size: 64,
        ask_head: &[],
        set_head: &[],
        asks: &[],
        sets: &[],
        editing: Editing::Direct,
        equalizer: None,
        reports: &[],
        rhythm: Rhythm::Announces,
        presumed_on: false,
        transfer: Transfer::Stream {
            id: 0,
            wake_with: None,
        },
    };

    pub fn covers(&self, vendor: u16, product: u16) -> bool {
        self.vendors.contains(&vendor) && self.products.contains(&product)
    }

    pub fn question(&self, ask: &Ask) -> Vec<u8> {
        match ask {
            Ask::Code(code) => self.packet(self.ask_head, &[*code]),
            Ask::Packet(packet) => self.packet(packet, &[]),
        }
    }

    pub fn packet(&self, head: &[u8], body: &[u8]) -> Vec<u8> {
        let mut packet = [head, body].concat();
        packet.resize(self.size, 0);
        packet
    }

    /// Unknown reports mean nothing.
    pub fn updates_in(&self, report: &[u8]) -> Vec<Update> {
        self.reports
            .iter()
            .filter(|layout| layout.fits(report))
            .flat_map(|layout| layout.updates_in(report))
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rhythm {
    /// Reports changes by itself.
    Announces,
    /// Silent. Ask every round.
    EachRound,
    /// Silent, and gets upset if asked too often.
    Seldom,
}

pub enum Ask {
    /// A code after the usual head.
    Code(u8),
    /// A complete packet.
    Packet(&'static [u8]),
}

/// How to change a setting.
pub struct Set {
    pub setting: Setting,
    pub code: u8,
    pub value: fn(&Update) -> [u8; 2],
    /// The complete packet, for settings that don't follow the pattern.
    pub packet: Option<fn(&Update) -> Vec<u8>>,
}

pub const fn set(setting: Setting, code: u8) -> Set {
    set_as(setting, code, plain)
}

pub const fn set_as(setting: Setting, code: u8, value: fn(&Update) -> [u8; 2]) -> Set {
    Set {
        setting,
        code,
        value,
        packet: None,
    }
}

pub const fn set_with(setting: Setting, packet: fn(&Update) -> Vec<u8>) -> Set {
    Set {
        packet: Some(packet),
        ..set(setting, 0)
    }
}

/// Switches are 0 or 1, volume goes as is, times are in minutes.
pub fn plain(update: &Update) -> [u8; 2] {
    let value = match *update {
        Update::MicMuted(on)
        | Update::SideTone(on)
        | Update::Surround(on)
        | Update::VoicePrompts(on)
        | Update::PlaybackMuted(on)
        | Update::NoiseGate(on) => u8::from(on),
        Update::SideToneLevel(level) => level,
        Update::IdleOff(delay) => (delay.as_secs() / 60) as u8,
        _ => 0,
    };
    [value, 0]
}

/// For headsets that only know never, 10, 20 and 30 minutes.
pub fn nearest_step(minutes: u8) -> u8 {
    match minutes {
        0 => 0,
        1..15 => 10,
        15..25 => 20,
        _ => 30,
    }
}

pub enum Editing {
    /// One packet with the new value.
    Direct,
    /// The packet toggles, so it is only sent if the value differs.
    Flip,
    /// All settings share one block. Read it, change it, write it back. Codes are offsets in it.
    Block {
        ask: &'static [u8],
        /// How the report with the block starts.
        report_head: &'static [u8],
        /// `None` if the values make no sense.
        find: fn(&[u8]) -> Option<&[u8]>,
    },
}

/// One report layout.
pub struct Report {
    /// Fixed bytes, as (offset, value).
    pub marks: &'static [(usize, u8)],
    /// For checks that marks can't express.
    pub only_if: fn(&[u8]) -> bool,
    /// Offsets of the code and the value.
    pub code: usize,
    pub value: usize,
    /// One code can mean several things.
    pub codes: &'static [(&'static [u8], Meaning)],
}

impl Report {
    fn fits(&self, report: &[u8]) -> bool {
        self.marks.iter().all(|&(at, byte)| report[at] == byte) && (self.only_if)(report)
    }

    fn updates_in<'a>(&'a self, report: &'a [u8]) -> impl Iterator<Item = Update> + 'a {
        let value = report[self.value];
        self.codes
            .iter()
            .filter(|(codes, _)| codes.contains(&report[self.code]))
            .filter_map(move |(_, meaning)| match meaning {
                Meaning::Is(wanted, update) => Some(update(value == *wanted)),
                Meaning::Number(update) => Some(update(value)),
                Meaning::Read(update) => update(report),
            })
    }
}

pub enum Meaning {
    /// On if the value is this one.
    Is(u8, fn(bool) -> Update),
    Number(fn(u8) -> Update),
    /// Anything else. Gets the whole report.
    Read(fn(&[u8]) -> Option<Update>),
}

pub fn always(_report: &[u8]) -> bool {
    true
}

pub fn minutes(count: u8) -> Update {
    Update::IdleOff(Duration::from_secs(u64::from(count) * 60))
}

pub fn power(code: u8) -> Update {
    Update::Power(match code {
        0 => Power::OnBattery,
        1 => Power::Charging,
        2 => Power::Full,
        _ => Power::Fault,
    })
}

pub enum Transfer {
    /// Reports come by themselves, with this ID.
    Stream {
        id: u8,
        /// Read this input report before each packet. It wakes some units.
        wake_with: Option<u8>,
    },
    /// Every answer has to be fetched.
    Pickup(Pickup),
}

pub struct Pickup {
    /// Feature reports both ways. Otherwise output reports, answered by input reports.
    pub feature: bool,
    pub id: u8,
    /// How long the headset needs to answer.
    pub settle: Duration,
    /// Keep trying until the answer fits.
    pub retry: bool,
    /// Some packets get no answer.
    pub answered: fn(packet: &[u8]) -> bool,
    /// Tells a new answer from an old one.
    pub fits: fn(packet: &[u8], report: &[u8]) -> bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_codes_are_not_mistaken_for_known_ones() {
        assert_eq!(power(2), Update::Power(Power::Full));
        assert_eq!(power(3), Update::Power(Power::Fault));
    }
}
