//! Cloud Alpha S, through its USB control box. Side tone can only be toggled.

use std::time::Duration;

use super::{super::profile::*, HP, HYPERX};
use crate::headset::{Rhythm, Setting, Update};

pub static ALPHA_S: Profile = Profile {
    vendors: &[HP, HYPERX],
    products: &[0x16ED, 0x0C91],
    usage: Some((0xFF13, 0x0001)),
    size: 62,
    ask_head: &HEAD,
    set_head: &HEAD,
    asks: &[Ask::Code(0x09)],
    sets: &[set(Setting::SideTone, 0x07)],
    editing: Editing::Flip,
    reports: &[Report {
        marks: &[(0, HEAD[0])],
        only_if: is_answer,
        code: 4,
        value: 14,
        codes: &[
            (&[HEAD[4]], Meaning::Read(side_tone)),
            (&[HEAD[4]], Meaning::Read(mute)),
            (&[HEAD[4]], Meaning::Read(surround)),
        ],
    }],
    rhythm: Rhythm::EachRound,
    presumed_on: true,
    transfer: Transfer::Pickup(Pickup {
        feature: false,
        id: HEAD[0],
        settle: Duration::from_millis(100),
        retry: true,
        answered: always,
        fits: |_, report| report[0] == HEAD[0] && report[4] == HEAD[4] && is_answer(report),
    }),
    ..Profile::TYPICAL
};

const HEAD: [u8; 10] = [0x06, 0x00, 0x01, 0x00, 0x9B, 0x00, 0x00, 0x68, 0x4A, 0x8E];

fn is_answer(report: &[u8]) -> bool {
    report[5] & 0x80 != 0
}

fn side_tone(report: &[u8]) -> Option<Update> {
    Some(Update::SideTone(report[14] & 0b01 != 0))
}

fn mute(report: &[u8]) -> Option<Update> {
    Some(Update::MicMuted(report[14] & 0b10 != 0))
}

fn surround(report: &[u8]) -> Option<Update> {
    Some(Update::Surround(report[12] & 0b10 != 0))
}
