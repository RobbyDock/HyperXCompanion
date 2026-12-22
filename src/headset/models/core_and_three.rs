//! Cloud II Core Wireless and Cloud III Wireless, which share most of their codes.

use super::super::profile::*;
use crate::headset::{Setting, Update};

pub static TWO_CORE_WIRELESS: Profile = Profile {
    products: &[0x069F, 0x0995],
    ask_head: &[HEAD],
    set_head: &[HEAD],
    asks: &[
        Ask::Code(0x82),
        Ask::Code(0x8A),
        Ask::Code(0x89),
        Ask::Code(0x85),
        Ask::Code(0x86),
        Ask::Code(0x84),
        Ask::Code(0x88),
        Ask::Code(0x87),
        Ask::Code(0x8D),
    ],
    test_with: 2,
    sets: &[
        set(Setting::SideTone, 0x01),
        set(Setting::IdleOff, 0x02),
        set(Setting::MicMute, 0x03),
        set(Setting::PlaybackMute, 0x04),
        set_as(Setting::SideToneLevel, 0x05, step),
        set(Setting::NoiseGate, 0x0F),
    ],
    reports: &[Report {
        marks: &[(0, HEAD)],
        only_if: always,
        code: 1,
        value: 2,
        codes: &[
            (&[0x82, 0x0B], Meaning::Is(1, Update::Online)),
            (&[0x84, 0x01, 0x09], Meaning::Is(1, Update::SideTone)),
            (&[0x85, 0x02], Meaning::Number(minutes)),
            (&[0x86, 0x03, 0x0A], Meaning::Is(1, Update::MicMuted)),
            (&[0x87, 0x04], Meaning::Is(1, Update::PlaybackMuted)),
            (&[0x88, 0x05], Meaning::Number(level)),
            (&[0x89, 0x0D], Meaning::Read(battery)),
            (&[0x8A, 0x0C], Meaning::Number(power)),
            (&[0x8D, 0x0F], Meaning::Is(1, Update::NoiseGate)),
        ],
    }],
    presumed_on: true,
    ..Profile::TYPICAL
};

pub static THREE_WIRELESS: Profile = Profile {
    products: &[0x05B7, 0x0C9D, 0x0FCC],
    size: 62,
    ask_head: &[HEAD],
    set_head: &[HEAD],
    asks: &[
        Ask::Code(0x82),
        Ask::Code(0x8A),
        Ask::Code(0x89),
        Ask::Code(0x85),
        Ask::Code(0x86),
        Ask::Code(0x84),
        Ask::Code(0x88),
        Ask::Code(0x87),
    ],
    test_with: 2,
    sets: &[
        set(Setting::SideTone, 0x01),
        set(Setting::IdleOff, 0x02),
        set(Setting::MicMute, 0x03),
        set(Setting::PlaybackMute, 0x04),
        set(Setting::SideToneLevel, 0x05),
    ],
    reports: &[Report {
        marks: &[(0, HEAD)],
        only_if: always,
        code: 1,
        value: 2,
        codes: &[
            (&[0x82, 0x0B], Meaning::Is(1, Update::Online)),
            (&[0x85], Meaning::Number(minutes)),
            (&[0x86, 0x0A], Meaning::Is(1, Update::MicMuted)),
            (&[0x87], Meaning::Is(1, Update::PlaybackMuted)),
            (&[0x89, 0x0D], Meaning::Read(battery)),
            (&[0x8A, 0x0C], Meaning::Number(power)),
        ],
    }],
    ..Profile::TYPICAL
};

const HEAD: u8 = 0x66;

/// The Core goes from -5 to 5.
const HIGHEST_STEP: i8 = 5;
const STEP: u8 = 25;

fn step(update: &Update) -> [u8; 2] {
    let Update::SideToneLevel(level) = *update else {
        return [0; 2];
    };
    let nearest = (u16::from(level.min(250)) + u16::from(STEP / 2)) / u16::from(STEP);
    [(nearest as i8 - HIGHEST_STEP) as u8, 0]
}

fn level(step: u8) -> Update {
    let step = (step as i8).clamp(-HIGHEST_STEP, HIGHEST_STEP);
    Update::SideToneLevel((step + HIGHEST_STEP) as u8 * STEP)
}

/// No voltage means no battery level either.
fn battery(report: &[u8]) -> Option<Update> {
    (report[2..4] != [0, 0]).then_some(Update::Battery(report[4]))
}
