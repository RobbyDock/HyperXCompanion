//! Cloud Alpha Wireless.

use super::{super::profile::*, HP, HYPERX};
use crate::headset::{Setting, Update};

pub static ALPHA_WIRELESS: Profile = Profile {
    vendors: &[HP, HYPERX],
    products: &[0x1743, 0x1765, 0x098D],
    ask_head: &HEAD,
    set_head: &HEAD,
    asks: &[
        Ask::Code(0x03),
        Ask::Code(0x0C),
        Ask::Code(0x0B),
        Ask::Code(0x07),
        Ask::Code(0x0A),
        Ask::Code(0x05),
        Ask::Code(0x06),
        Ask::Code(0x09),
    ],
    test_with: 2,
    sets: &[
        set(Setting::SideTone, 0x10),
        set_as(Setting::SideToneLevel, 0x11, gain),
        set(Setting::IdleOff, 0x12),
        set(Setting::VoicePrompts, 0x13),
        set(Setting::MicMute, 0x15),
    ],
    reports: &[Report {
        marks: &[(0, HEAD[0]), (1, HEAD[1])],
        only_if: always,
        code: 2,
        value: 3,
        codes: &[
            (&[0x03, 0x24], Meaning::Is(2, Update::Online)),
            (&[0x05, 0x10, 0x22], Meaning::Is(1, Update::SideTone)),
            (&[0x06, 0x11], Meaning::Read(level)),
            (&[0x07, 0x12], Meaning::Number(minutes)),
            (&[0x09, 0x13], Meaning::Is(1, Update::VoicePrompts)),
            (&[0x0A, 0x15, 0x23], Meaning::Is(1, Update::MicMuted)),
            (&[0x0B, 0x25], Meaning::Number(Update::Battery)),
            (&[0x0C, 0x26], Meaning::Number(power)),
        ],
    }],
    transfer: Transfer::Stream {
        id: HEAD[0],
        wake_with: None,
    },
    ..Profile::TYPICAL
};

const HEAD: [u8; 2] = [0x21, 0xBB];

/// Volume is in dB here.
const QUIETEST: f32 = -4.0;
const LOUDEST: f32 = 18.0;
const FULL_LEVEL: f32 = 250.0;

fn gain(update: &Update) -> [u8; 2] {
    let Update::SideToneLevel(level) = *update else {
        return [0; 2];
    };
    let part = (f32::from(level) / FULL_LEVEL).min(1.0);
    let gain = QUIETEST + part * (LOUDEST - QUIETEST);
    (gain.round() as i16).to_be_bytes()
}

fn level(report: &[u8]) -> Option<Update> {
    let gain = f32::from(i16::from_be_bytes([report[3], report[4]]));
    let part = (gain.clamp(QUIETEST, LOUDEST) - QUIETEST) / (LOUDEST - QUIETEST);
    Some(Update::SideToneLevel((part * FULL_LEVEL).round() as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_gain_survives_a_round_trip() {
        for gain_in in -4i16..=18 {
            let [high, low] = gain_in.to_be_bytes();
            let update = level(&[0, 0, 0, high, low]).unwrap();
            assert_eq!(gain(&update), [high, low], "{gain_in} dB");
        }
        assert_eq!(gain(&Update::SideToneLevel(u8::MAX)), [0, 18]);
    }
}
