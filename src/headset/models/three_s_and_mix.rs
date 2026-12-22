//! Cloud III S Wireless, Cloud Stinger 3 Wireless and Cloud MIX 2. Same packets, mostly the
//! same codes.

use std::time::Duration;

use super::super::profile::*;
use crate::headset::{Setting, Update};

pub static THREE_S_WIRELESS: Profile = Profile {
    products: &[0x06BE, 0x02CC],
    ask_head: &ASK,
    set_head: &SET,
    asks: &[
        Ask::Code(0x02),
        Ask::Code(0x48),
        Ask::Code(0x06),
        Ask::Code(0x4B),
        Ask::Code(0x04),
        Ask::Code(0x16),
        Ask::Code(0x14),
    ],
    test_with: 2,
    sets: &[
        set(Setting::MicMute, 0x01),
        set(Setting::VoicePrompts, 0x0B),
        set(Setting::SideTone, 0x0D),
        set_as(Setting::IdleOff, 0x4A, seconds),
    ],
    equalizer: Some(0x5F),
    reports: &[
        Report {
            marks: &[(0, 0x0C)],
            // No value yet
            only_if: |report| report[6] != 0xFF,
            code: 5,
            value: 6,
            codes: &[
                (&[0x02], Meaning::Is(2, Update::Online)),
                (&[0x04], Meaning::Is(1, Update::MicMuted)),
                (&[0x06], Meaning::Number(Update::Battery)),
                (&[0x14], Meaning::Is(1, Update::VoicePrompts)),
                (&[0x16], Meaning::Is(1, Update::SideTone)),
                (&[0x48], Meaning::Number(power)),
                (&[0x4B], Meaning::Read(idle_off)),
            ],
        },
        Report {
            marks: &[(0, 0x0D)],
            only_if: always,
            code: 4,
            value: 5,
            codes: &[
                (&[0x01], Meaning::Number(Update::Battery)),
                (&[0x03], Meaning::Is(1, Update::MicMuted)),
                (&[0x05], Meaning::Is(1, Update::SideTone)),
                (&[0x0A], Meaning::Number(power)),
                (&[0x0C], Meaning::Is(1, Update::Online)),
            ],
        },
        Report {
            marks: &[],
            only_if: always,
            code: 0,
            value: 1,
            codes: &[(&[0x05], Meaning::Read(mute_button))],
        },
    ],
    ..Profile::TYPICAL
};

pub static STINGER_3_WIRELESS: Profile = Profile {
    // PC, Xbox and PlayStation
    products: &[0x01C6, 0x0DC5, 0x03C6],
    usage: Some((0x01C0, 0x0001)),
    ask_head: &ASK,
    set_head: &SET,
    asks: &[
        Ask::Code(0x02),
        Ask::Code(0x06),
        Ask::Code(0x4B),
        Ask::Code(0x04),
        Ask::Code(0x16),
    ],
    test_with: 1,
    sets: &[
        set(Setting::SideTone, 0x0D),
        set_as(Setting::IdleOff, 0x4A, nearest_seconds),
    ],
    reports: &[
        Report {
            marks: &[(0, 0x0C), (1, 0x02), (2, 0x03)],
            // No value yet
            only_if: |report| report[6] != 0xFF,
            code: 5,
            value: 6,
            codes: &[
                (&[0x02], Meaning::Is(2, Update::Online)),
                (&[0x04], Meaning::Is(1, Update::MicMuted)),
                (&[0x06], Meaning::Number(Update::Battery)),
                (&[0x16], Meaning::Is(1, Update::SideTone)),
                (&[0x4B], Meaning::Read(idle_off)),
            ],
        },
        Report {
            marks: &[(0, 0x0D), (1, 0x02), (2, 0x03)],
            only_if: always,
            code: 4,
            value: 5,
            codes: &[
                (&[0x01], Meaning::Number(Update::Battery)),
                (&[0x03], Meaning::Is(1, Update::MicMuted)),
                (&[0x0A], Meaning::Number(power)),
                (&[0x0C], Meaning::Is(1, Update::Online)),
            ],
        },
    ],
    ..Profile::TYPICAL
};

pub static MIX_2: Profile = Profile {
    products: &[0x0FAE],
    test: true,
    ask_head: &ASK,
    set_head: &SET,
    asks: &[
        Ask::Code(0x02),
        Ask::Code(0x06),
        Ask::Code(0x04),
        Ask::Code(0x16),
    ],
    sets: &[set(Setting::MicMute, 0x01), set(Setting::SideTone, 0x0D)],
    reports: &[
        Report {
            marks: &[(1, 0x02), (2, 0x03), (3, 1), (4, 0)],
            only_if: |report| report[0] != 0x0C,
            code: 5,
            value: 6,
            codes: &[
                (&[0x02], Meaning::Is(1, Update::Online)),
                (&[0x04], Meaning::Is(1, Update::MicMuted)),
                (&[0x06], Meaning::Number(Update::Battery)),
                (&[0x16], Meaning::Is(1, Update::SideTone)),
            ],
        },
        Report {
            marks: &[(1, 0x02), (2, 0x03), (3, 0)],
            only_if: |report| report[0] != 0x0D,
            code: 4,
            value: 5,
            codes: &[
                (&[0x01], Meaning::Number(Update::Battery)),
                (&[0x03], Meaning::Is(1, Update::MicMuted)),
                (&[0x04], Meaning::Is(1, Update::Online)),
            ],
        },
    ],
    ..Profile::TYPICAL
};

const ASK: [u8; 5] = [0x0C, 0x02, 0x03, 0x01, 0x00];
const SET: [u8; 5] = [0x0C, 0x02, 0x03, 0x00, 0x00];

/// Seconds in the packet, minutes in the panel.
fn seconds(update: &Update) -> [u8; 2] {
    let [minutes, _] = plain(update);
    (u16::from(minutes) * 60).to_be_bytes()
}

/// The Stinger 3 only knows never, 10, 20 and 30 minutes.
fn nearest_seconds(update: &Update) -> [u8; 2] {
    let [minutes, _] = plain(update);
    (u16::from(nearest_step(minutes)) * 60).to_be_bytes()
}

fn idle_off(report: &[u8]) -> Option<Update> {
    let seconds = u16::from_be_bytes([report[6], report[7]]);
    Some(Update::IdleOff(Duration::from_secs(seconds.into())))
}

fn mute_button(report: &[u8]) -> Option<Update> {
    Some(Update::MicMuted(report[1] & 0b10 != 0))
}
