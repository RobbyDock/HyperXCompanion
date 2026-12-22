//! Cloud Alpha 2 Wireless, Cloud Flight 2 and paired Cloud III S Wireless. They keep all audio settings in one block.

use std::time::Duration;

use super::super::profile::*;
use crate::headset::{Power, Setting, Update};

pub static ALPHA_2_WIRELESS: Profile = Profile {
    products: &[0x08BE],
    usage: Some((0xFF13, 0xFF00)),
    asks: &[
        Ask::Packet(&[0x52, 0x01]),
        Ask::Packet(&[0x50, 0x02]),
        Ask::Packet(&ASK_IDLE),
        Ask::Packet(&ASK_BLOCK),
    ],
    set_head: &[0x60, 0x01],
    sets: &[
        set(Setting::SideTone, SIDE_TONE),
        set_as(Setting::SideToneLevel, VOLUME, step),
        set_with(Setting::IdleOff, set_idle),
    ],
    editing: Editing::Block {
        ask: &ASK_BLOCK,
        report_head: &BLOCK_HEAD,
        find: block,
    },
    reports: &[
        ONLINE,
        BATTERY,
        IDLE,
        Report {
            marks: &[(0, 0xFB)],
            only_if: always,
            code: 1,
            value: 2,
            codes: &[(&[0x0A], Meaning::Read(online))],
        },
        Report {
            marks: &[(0, BLOCK_HEAD[0])],
            only_if: |report| block(report).is_some(),
            code: 1,
            value: BLOCK_AT + SIDE_TONE as usize,
            codes: &[
                (&[BLOCK_HEAD[1]], Meaning::Is(1, Update::SideTone)),
                (&[BLOCK_HEAD[1]], Meaning::Read(level)),
            ],
        },
    ],
    ..Profile::TYPICAL
};

pub static FLIGHT_2: Profile = Profile {
    // PC and PlayStation, Xbox
    products: &[0x0AC1, 0x0CC1],
    usage: Some((0xFF90, 0xFF00)),
    asks: &[
        Ask::Packet(&[0x52, 0x01]),
        Ask::Packet(&[0x50, 0x02]),
        Ask::Packet(&ASK_IDLE),
        Ask::Packet(&ASK_BLOCK),
    ],
    set_head: &[0x60, 0x01],
    sets: &[
        set(Setting::MicMute, MIC_MUTE),
        set(Setting::SideTone, SIDE_TONE),
        set_with(Setting::IdleOff, set_idle),
    ],
    editing: Editing::Block {
        ask: &ASK_BLOCK,
        report_head: &BLOCK_HEAD,
        find: switches,
    },
    reports: &[
        ONLINE,
        BATTERY,
        IDLE,
        Report {
            marks: &[(0, 0xFB)],
            only_if: always,
            code: 1,
            value: 2,
            codes: &[
                (&[0x0A], Meaning::Read(online)),
                (&[0x0D], Meaning::Is(1, Update::MicMuted)),
                // Reported as muted or not
                (&[0x0E], Meaning::Is(0, Update::SideTone)),
            ],
        },
        Report {
            marks: &[(0, BLOCK_HEAD[0])],
            only_if: |report| switches(report).is_some(),
            code: 1,
            value: BLOCK_AT + MIC_MUTE as usize,
            codes: &[(&[BLOCK_HEAD[1]], Meaning::Is(1, Update::MicMuted))],
        },
        Report {
            marks: &[(0, BLOCK_HEAD[0])],
            only_if: |report| switches(report).is_some(),
            code: 1,
            value: BLOCK_AT + SIDE_TONE as usize,
            codes: &[(&[BLOCK_HEAD[1]], Meaning::Is(1, Update::SideTone))],
        },
    ],
    ..Profile::TYPICAL
};

/// The Cloud III S Wireless on an Instant Pair receiver. With its own dongle it speaks another
/// language.
pub static THREE_S_PAIRED: Profile = Profile {
    asks: &[
        Ask::Packet(&[0x52, 0x01]),
        Ask::Packet(&[0x50, 0x02]),
        Ask::Packet(&ASK_IDLE),
        Ask::Packet(&ASK_BLOCK),
    ],
    set_head: &[0x60, 0x01],
    sets: &[
        set(Setting::SideTone, SIDE_TONE),
        set_with(Setting::IdleOff, set_idle),
    ],
    editing: Editing::Block {
        ask: &ASK_BLOCK,
        report_head: &BLOCK_HEAD,
        find: switches,
    },
    reports: &[
        ONLINE,
        BATTERY,
        IDLE,
        Report {
            marks: &[(0, 0xFB)],
            only_if: always,
            code: 1,
            value: 2,
            codes: &[
                (&[0x0A], Meaning::Read(online)),
                (&[0x0D], Meaning::Is(1, Update::MicMuted)),
                (&[0x0E], Meaning::Is(1, Update::SideTone)),
            ],
        },
        Report {
            marks: &[(0, BLOCK_HEAD[0])],
            only_if: |report| switches(report).is_some(),
            code: 1,
            value: BLOCK_AT + MIC_MUTE as usize,
            codes: &[(&[BLOCK_HEAD[1]], Meaning::Is(1, Update::MicMuted))],
        },
        Report {
            marks: &[(0, BLOCK_HEAD[0])],
            only_if: |report| switches(report).is_some(),
            code: 1,
            value: BLOCK_AT + SIDE_TONE as usize,
            codes: &[(&[BLOCK_HEAD[1]], Meaning::Is(1, Update::SideTone))],
        },
    ],
    ..Profile::TYPICAL
};

const ONLINE: Report = Report {
    marks: &[(0, 0x53)],
    only_if: always,
    code: 1,
    value: 2,
    codes: &[(&[0x01], Meaning::Read(online))],
};

const BATTERY: Report = Report {
    marks: &[(0, 0x51)],
    only_if: |report| report[2] <= 100,
    code: 1,
    value: 2,
    codes: &[
        (&[0x02], Meaning::Number(Update::Battery)),
        (&[0x02], Meaning::Read(charging)),
    ],
};

const IDLE: Report = Report {
    marks: &[(0, 0x55)],
    only_if: always,
    code: 1,
    value: 2,
    codes: &[(&[0x02], Meaning::Read(idle_off))],
};

/// Both are about profile 1, which is the only one.
const ASK_IDLE: [u8; 3] = [0x54, 0x02, 0x01];
const SET_IDLE: [u8; 4] = [0x54, 0x01, 0x01, 0x00];
/// 300 hours stand for never.
const NEVER: u32 = 300 * 60 * 60;

const ASK_BLOCK: [u8; 2] = [0x60, 0x02];
const BLOCK_HEAD: [u8; 2] = [0x61, 0x02];
/// Offset in the report, and length.
const BLOCK_AT: usize = 4;
const BLOCK_SIZE: usize = 12;
/// Offsets in the block.
const MIC_MUTE: u8 = 0;
const SIDE_TONE: u8 = 4;
const VOLUME: u8 = 5;
const PRESET: u8 = 11;

const HIGHEST_STEP: u16 = 20;
const FULL_LEVEL: u16 = 250;

fn block(report: &[u8]) -> Option<&[u8]> {
    let block = &report[BLOCK_AT..][..BLOCK_SIZE];
    let value = |at: u8| u16::from(block[usize::from(at)]);
    let sane =
        value(SIDE_TONE) < 2 && value(VOLUME) <= HIGHEST_STEP && (1..=3).contains(&value(PRESET));
    sane.then_some(block)
}

/// The Flight 2 only fills in the switches.
fn switches(report: &[u8]) -> Option<&[u8]> {
    let block = &report[BLOCK_AT..][..BLOCK_SIZE];
    let sane = [MIC_MUTE, SIDE_TONE]
        .into_iter()
        .all(|at| block[usize::from(at)] < 2);
    sane.then_some(block)
}

fn step(update: &Update) -> [u8; 2] {
    let [level, _] = plain(update);
    let scaled = u16::from(level).min(FULL_LEVEL) * HIGHEST_STEP;
    [((scaled + FULL_LEVEL / 2) / FULL_LEVEL) as u8, 0]
}

fn level(report: &[u8]) -> Option<Update> {
    let step = u16::from(report[BLOCK_AT + usize::from(VOLUME)]);
    Some(Update::SideToneLevel(
        (step * FULL_LEVEL / HIGHEST_STEP) as u8,
    ))
}

fn set_idle(update: &Update) -> Vec<u8> {
    let [minutes, _] = plain(update);
    let seconds = match nearest_step(minutes) {
        0 => NEVER,
        minutes => u32::from(minutes) * 60,
    };
    [&SET_IDLE[..], &seconds.to_le_bytes()[..3]].concat()
}

fn idle_off(report: &[u8]) -> Option<Update> {
    let seconds = u32::from_le_bytes([report[2], report[3], report[4], 0]);
    let seconds = if seconds >= NEVER { 0 } else { seconds };
    Some(Update::IdleOff(Duration::from_secs(seconds.into())))
}

fn online(report: &[u8]) -> Option<Update> {
    Some(Update::Online(report[2] != 0))
}

fn charging(report: &[u8]) -> Option<Update> {
    Some(Update::Power(match report[3] {
        1 => Power::Charging,
        _ => Power::OnBattery,
    }))
}
