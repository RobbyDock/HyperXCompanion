//! Cloud Stinger Core Wireless. Battery voltage only, no settings.

use std::time::Duration;

use super::{super::profile::*, HP, HYPERX};
use crate::headset::{Power, Rhythm, Update};

pub static STINGER_CORE_WIRELESS: Profile = Profile {
    vendors: &[HP, HYPERX],
    products: &[0x170B, 0x0A8E],
    test: true,
    asks: &[
        // Ask this first. The battery only answers while the headset is on.
        Ask::Packet(&[
            0xFF, 0x07, 0x00, 0xFD, 0x04, 0x00, 0x00, 0x02, 0x82, 0x03, 0x05, 0x29, 0x0F, 0x00,
            0x00, 0x03, 0x68, 0x10,
        ]),
        Ask::Packet(&[
            0xFF, 0x07, 0x00, 0xFD, 0x04, 0x0C, 0xF1, 0x02, 0x01, 0x04, 0xF0, 0x0C,
        ]),
    ],
    reports: &[Report {
        marks: &[(3, 0xFE), (5, 0x04)],
        only_if: |report| report[2] != 0,
        code: 4,
        value: 11,
        codes: &[
            (&[0x00], Meaning::Is(1, Update::Online)),
            (&[0x0C], Meaning::Read(charging)),
            (&[0x0C], Meaning::Read(charge)),
        ],
    }],
    rhythm: Rhythm::EachRound,
    transfer: Transfer::Pickup(Pickup {
        feature: true,
        id: 0xFF,
        settle: Duration::ZERO,
        retry: true,
        answered: always,
        // The dongle repeats its old answer until a new one is ready.
        fits: |packet, report| {
            report[2] != 0 && report[3] == 0xFE && report[4..6] == [packet[5], packet[4]]
        },
    }),
    ..Profile::TYPICAL
};

/// In mV, at 0, 10, 20 percent and so on.
type Curve = [u16; 11];
const DRAINING: Curve = [
    3517, 3651, 3700, 3738, 3763, 3785, 3838, 3905, 3954, 4042, 4121,
];
const CHARGING: Curve = [
    3400, 3831, 3871, 3916, 3930, 3946, 3967, 4000, 4050, 4090, 4130,
];

/// Byte 9 of a battery answer.
fn state(report: &[u8]) -> Option<Power> {
    match report[9] {
        3 => Some(Power::OnBattery),
        5 => Some(Power::Charging),
        6 => Some(Power::Full),
        _ => None,
    }
}

fn charging(report: &[u8]) -> Option<Update> {
    state(report).map(Update::Power)
}

fn charge(report: &[u8]) -> Option<Update> {
    let millivolts = u16::from_le_bytes([report[11], report[12]]);
    let percent = match state(report)? {
        Power::OnBattery => percent(&DRAINING, millivolts),
        Power::Charging => percent(&CHARGING, millivolts),
        _ => 100,
    };
    Some(Update::Battery(percent))
}

/// Linear between the two nearest points.
fn percent(curve: &Curve, millivolts: u16) -> u8 {
    let mut percent = 0;
    for pair in curve.windows(2) {
        let into = millivolts.clamp(pair[0], pair[1]) - pair[0];
        percent += into * 10 / (pair[1] - pair[0]);
    }
    percent as u8
}
