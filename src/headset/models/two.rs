//! Both versions of the Cloud II Wireless, plus the Cloud Flight S and Cloud Stinger 2
//! Wireless, which speak the same language.

use super::{super::profile::*, HYPERX};
use crate::headset::{Rhythm, Setting, Update};

pub static TWO_WIRELESS: Profile = Profile {
    vendors: &[HYPERX],
    products: &[0x1718, 0x0B92, 0x16EA, 0x16EB],
    size: 62,
    ask_head: &LONG_HEAD,
    set_head: &LONG_HEAD,
    asks: &[
        Ask::Code(0x03),
        Ask::Code(0x02),
        Ask::Code(0x1A),
        Ask::Code(0x01),
        // Surround
        Ask::Packet(&[0x06, 0x00, 0x00, 0x00, 0xFF, 0x00, 0x00, 0x68, 0x4A, 0x8E]),
    ],
    test_with: 2,
    sets: &[set(Setting::IdleOff, 0x18), set(Setting::SideTone, 0x19)],
    reports: &[
        Report {
            marks: &[(0, 0x0B), (2, 0xBB)],
            only_if: always,
            code: 3,
            value: 4,
            codes: &[
                (&[0x01], Meaning::Read(online)),
                (&[0x02], Meaning::Read(battery)),
                (&[0x03], Meaning::Number(power)),
                (&[0x08], Meaning::Is(1, Update::MicMuted)),
                (&[0x19], Meaning::Is(1, Update::SideTone)),
                (&[0x1A], Meaning::Number(minutes)),
            ],
        },
        Report {
            marks: &[],
            only_if: always,
            code: 0,
            value: 2,
            codes: &[(&[0x0A], Meaning::Read(surround))],
        },
    ],
    rhythm: Rhythm::Seldom,
    presumed_on: true,
    transfer: Transfer::Stream {
        id: 0,
        wake_with: Some(LONG_HEAD[0]),
    },
    ..Profile::TYPICAL
};

const LONG_HEAD: [u8; 15] = [
    0x06, 0x00, 0x02, 0x00, 0x9A, 0x00, 0x00, 0x68, 0x4A, 0x8E, 0x0A, 0x00, 0x00, 0x00, 0xBB,
];

/// Don't ask this one if it's on (code 1). It resets and unmutes the mic.
pub static TWO_WIRELESS_DTS: Profile = Profile {
    products: &[0x1718, 0x018B, 0x0D93, 0x0696],
    size: 20,
    ask_head: &SHORT_HEAD,
    set_head: &SHORT_HEAD,
    asks: &[
        Ask::Code(0x03),
        Ask::Code(0x02),
        Ask::Code(0x07),
        Ask::Code(0x05),
        Ask::Code(0x06),
        Ask::Code(0x0B),
    ],
    test_with: 2,
    sets: &[
        set(Setting::MicMute, 0x20),
        set(Setting::SideTone, 0x21),
        set(Setting::IdleOff, 0x22),
        set(Setting::SideToneLevel, 0x23),
    ],
    reports: &[Report {
        marks: &[(0, SHORT_HEAD[0]), (1, SHORT_HEAD[1]), (2, SHORT_HEAD[2])],
        only_if: always,
        code: 3,
        value: 4,
        codes: &[
            (&[0x01], Meaning::Read(online)),
            (&[0x02], Meaning::Read(battery)),
            (&[0x03], Meaning::Number(power)),
            (&[0x05, 0x20], Meaning::Is(1, Update::MicMuted)),
            (&[0x06, 0x21], Meaning::Is(1, Update::SideTone)),
            (&[0x07], Meaning::Number(minutes)),
            (&[0x0B], Meaning::Number(Update::SideToneLevel)),
        ],
    }],
    presumed_on: true,
    transfer: Transfer::Stream {
        id: 0x21,
        wake_with: None,
    },
    ..Profile::TYPICAL
};

const SHORT_HEAD: [u8; 3] = [0x06, 0xFF, 0xBB];

/// 2 means pairing.
fn online(report: &[u8]) -> Option<Update> {
    Some(Update::Online([1, 4].contains(&report[4])))
}

fn battery(report: &[u8]) -> Option<Update> {
    Some(Update::Battery(report[7]))
}

fn surround(report: &[u8]) -> Option<Update> {
    Some(Update::Surround(report[2] & 0b10 != 0))
}
