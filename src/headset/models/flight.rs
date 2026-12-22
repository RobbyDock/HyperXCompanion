//! Cloud Flight Wireless. Reports battery voltage instead of percent.

use super::{super::profile::*, HP, HYPERX};
use crate::headset::{Power, Update};

pub static FLIGHT_WIRELESS: Profile = Profile {
    vendors: &[HP, HYPERX],
    products: &[0x0E90, 0x1749, 0x16C4, 0x1723],
    asks: &[Ask::Packet(&[0x21, 0xFF, BATTERY])],
    reports: &[
        Report {
            marks: &[(0, 0x21), (1, 0xFF)],
            only_if: always,
            code: 2,
            value: 3,
            codes: &[
                (&[BATTERY], Meaning::Read(charge)),
                (&[BATTERY], Meaning::Read(charging)),
            ],
        },
        // Power button
        Report {
            marks: &[(0, 0x64)],
            only_if: always,
            code: 1,
            value: 1,
            codes: &[(&[1, 3], Meaning::Read(|_| Some(Update::Online(true))))],
        },
        // Microphone
        Report {
            marks: &[],
            only_if: always,
            code: 0,
            value: 1,
            codes: &[(&[0x65], Meaning::Is(4, Update::MicMuted))],
        },
    ],
    presumed_on: true,
    ..Profile::TYPICAL
};

const BATTERY: u8 = 0x05;
/// From this voltage on it is charging, in mV.
const CHARGER: u16 = 4116;
/// Where each further 5 percent start in mV, beginning with the second 5.
const STEPS: [u16; 19] = [
    3584, 3674, 3704, 3732, 3744, 3754, 3764, 3774, 3784, 3794, 3804, 3824, 3840, 3860, 3890, 3910,
    3940, 3960, 3970,
];

fn millivolts(report: &[u8]) -> u16 {
    u16::from_be_bytes([report[3], report[4]])
}

/// The voltage is useless while charging.
fn charge(report: &[u8]) -> Option<Update> {
    let millivolts = millivolts(report);
    let steps = STEPS.iter().filter(|step| **step <= millivolts).count() as u8;
    (millivolts < CHARGER).then_some(Update::Battery(5 + 5 * steps))
}

fn charging(report: &[u8]) -> Option<Update> {
    Some(Update::Power(if millivolts(report) < CHARGER {
        Power::OnBattery
    } else {
        Power::Charging
    }))
}
