//! Wired Cloud III and Cloud Alpha Air. Side tone is all they have.

use std::time::Duration;

use super::super::profile::*;
use crate::headset::{Rhythm, Setting, Update};

pub static THREE: Profile = Profile {
    products: &[0x089D, 0x03CC, 0x0ACE],
    asks: &[Ask::Code(ASK_SIDE_TONE)],
    sets: &[set(Setting::SideTone, 0x86)],
    reports: &[SIDE_TONE],
    ..WIRED
};

pub static ALPHA_AIR: Profile = Profile {
    products: &[0x07D0],
    asks: &[Ask::Code(ASK_SIDE_TONE), Ask::Code(ASK_VOLUME)],
    sets: &[
        set(Setting::SideTone, 0x86),
        set_as(Setting::SideToneLevel, 0x85, decibels),
    ],
    reports: &[
        SIDE_TONE,
        Report {
            marks: &[(0, HEAD)],
            only_if: |report| (QUIETEST..=LOUDEST).contains(&(report[2] as i8)),
            code: 1,
            value: 2,
            codes: &[(&[ASK_VOLUME], Meaning::Number(level))],
        },
    ],
    ..WIRED
};

const WIRED: Profile = Profile {
    test: true,
    size: 62,
    ask_head: &[HEAD],
    set_head: &[HEAD],
    rhythm: Rhythm::EachRound,
    presumed_on: true,
    transfer: Transfer::Pickup(Pickup {
        feature: true,
        id: HEAD,
        settle: Duration::from_millis(500),
        retry: false,
        answered: |packet| [ASK_SIDE_TONE, ASK_VOLUME].contains(&packet[1]),
        fits: |_, _| true,
    }),
    ..Profile::TYPICAL
};

const SIDE_TONE: Report = Report {
    marks: &[(0, HEAD)],
    // An answer about the volume
    only_if: |report| report[1] != ASK_VOLUME,
    code: 2,
    value: 2,
    codes: &[(&[0, 1], Meaning::Is(1, Update::SideTone))],
};

const HEAD: u8 = 0x20;
const ASK_VOLUME: u8 = 0x05;
const ASK_SIDE_TONE: u8 = 0x06;

/// Side tone volume in dB.
const QUIETEST: i8 = -60;
const LOUDEST: i8 = -6;
const FULL_LEVEL: u16 = 250;
const RANGE: u16 = (LOUDEST - QUIETEST) as u16;

fn decibels(update: &Update) -> [u8; 2] {
    let [level, _] = plain(update);
    let above = (u16::from(level).min(FULL_LEVEL) * RANGE + FULL_LEVEL / 2) / FULL_LEVEL;
    [(QUIETEST + above as i8) as u8, 0]
}

fn level(decibels: u8) -> Update {
    let above = (decibels as i8 - QUIETEST) as u16;
    Update::SideToneLevel(((above * FULL_LEVEL + RANGE / 2) / RANGE) as u8)
}
