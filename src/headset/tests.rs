//! Runs every model against a fake headset.

use super::{
    fake::FakeHeadset,
    models::{HP, HYPERX},
    search::{pick, Candidate},
    usb::UsbHeadset,
    *,
};

fn open(fake: &FakeHeadset, (vendor, product): (u16, u16)) -> UsbHeadset {
    fake.open(vendor, product)
}

/// One fixed reply per query. `command` is the offset of the command byte.
fn answering(command: usize, replies: &'static [(u8, &'static [u8])]) -> FakeHeadset {
    let fake = FakeHeadset::default();
    fake.on_write(move |packet| {
        let matching = replies.iter().filter(|(id, _)| *id == packet[command]);
        matching.map(|(_, reply)| reply.to_vec()).collect()
    });
    fake
}

fn read_state(fake: &FakeHeadset, ids: (u16, u16)) -> HeadsetState {
    let mut device = open(fake, ids);
    device.read_all().expect("the headset answers");
    device.state().clone()
}

fn packets_for(ids: (u16, u16), event: Update, length: usize) -> Vec<Vec<u8>> {
    let fake = FakeHeadset::default();
    open(&fake, ids).change(&event).unwrap();
    fake.written()
        .into_iter()
        .map(|packet| packet[..length].to_vec())
        .collect()
}

fn minutes(minutes: u64) -> Duration {
    Duration::from_secs(minutes * 60)
}

#[test]
fn every_headset_has_one_profile_and_a_udev_rule() {
    let rules = include_str!("../../99-hyperx-companion.rules").to_lowercase();
    for profile in models::ALL {
        for product in profile.products {
            for &vendor in profile.vendors {
                let covering = models::ALL
                    .iter()
                    .filter(|other| other.covers(vendor, *product));
                assert_eq!(covering.count(), 1, "{vendor:04x}:{product:04x}");
            }
            assert!(
                rules.contains(&format!("\"{product:04x}\"")),
                "no udev rule for {product:04x}"
            );
        }
    }
}

mod reading {
    use super::*;

    #[test]
    fn alpha_wireless() {
        let fake = answering(
            2,
            &[
                (3, &[33, 187, 3, 2]),
                (12, &[33, 187, 12, 1]),
                (11, &[33, 187, 11, 78]),
                (7, &[33, 187, 7, 20]),
                (10, &[33, 187, 10, 1]),
                (5, &[33, 187, 5, 1]),
                (6, &[33, 187, 6, 0, 7]),
                (9, &[33, 187, 9, 0]),
            ],
        );
        let device = read_state(&fake, (HP, 0x098D));
        assert_eq!(device.online, Some(true));
        assert_eq!(device.power, Some(Power::Charging));
        assert_eq!(device.battery, Some(78));
        assert_eq!(device.idle_off, Some(minutes(20)));
        assert_eq!(device.mic_muted, Some(true));
        assert_eq!(device.side_tone, Some(true));
        assert_eq!(device.side_tone_level, Some(125));
        assert_eq!(device.voice_prompts, Some(false));
    }

    #[test]
    fn ii_wireless_and_cloud_flight_s() {
        let fake = answering(
            15,
            &[
                (3, &[11, 0, 187, 3, 2, 0, 0, 0]),
                (2, &[11, 0, 187, 2, 0, 0, 0, 64]),
                (26, &[11, 0, 187, 26, 10, 0, 0, 0]),
                // The mute query is also answered with the side tone.
                (1, &[11, 0, 187, 8, 1, 0, 0, 0]),
                (1, &[11, 0, 187, 25, 1, 0, 0, 0]),
                (0, &[10, 0, 2, 0, 0, 0, 0, 0]),
            ],
        );
        for product in [0x1718, 0x16EA] {
            let device = read_state(&fake, (HYPERX, product));
            assert_eq!(device.power, Some(Power::Full));
            assert_eq!(device.battery, Some(64));
            assert_eq!(device.idle_off, Some(minutes(10)));
            assert_eq!(device.mic_muted, Some(true));
            assert_eq!(device.side_tone, Some(true));
            assert_eq!(device.surround, Some(true));
        }
    }

    #[test]
    fn ii_wireless_reports_when_it_is_switched_on_and_off() {
        let fake = FakeHeadset::default();
        let mut device = open(&fake, (HYPERX, 0x1718));
        for (status, connected) in [(1, true), (2, false), (4, true), (3, false)] {
            fake.report(&[11, 0, 187, 1, status, 0, 0, 0]);
            device.listen(Duration::ZERO).unwrap();
            assert_eq!(device.state().online, Some(connected));
        }
        // No battery answer means the headset is gone.
        assert!(device.read_all().is_err());
    }

    #[test]
    fn stinger_core_charging_states() {
        use Power::*;
        for (state, millivolts, power, battery) in [
            (5, 3946u16, Some(Charging), Some(50)),
            (5, 9999, Some(Charging), Some(100)),
            (6, 0, Some(Full), Some(100)),
            (3, 0, Some(OnBattery), Some(0)),
            (9, 3946, None, None),
        ] {
            let fake = FakeHeadset::default();
            fake.on_write(move |packet| {
                let mut reply = vec![0; 64];
                reply[..6].copy_from_slice(&[255, 7, 1, 0xFE, packet[5], packet[4]]);
                reply[9] = state;
                reply[11..13].copy_from_slice(&millivolts.to_le_bytes());
                if packet[5] == 0 {
                    reply[11] = 1;
                }
                vec![reply]
            });
            let device = read_state(&fake, (HYPERX, 0x170B));
            assert_eq!((device.power, device.battery), (power, battery));
        }
    }

    #[test]
    fn ii_wireless_dts() {
        let fake = answering(
            3,
            &[
                (3, &[6, 255, 187, 3, 0, 0, 0, 0]),
                (2, &[6, 255, 187, 2, 0, 0, 0, 91]),
                (7, &[6, 255, 187, 7, 30, 0, 0, 0]),
                (5, &[6, 255, 187, 5, 0, 0, 0, 0]),
                (6, &[6, 255, 187, 6, 1, 0, 0, 0]),
                (11, &[6, 255, 187, 11, 100, 0, 0, 0]),
            ],
        );
        let device = read_state(&fake, (HP, 0x018B));
        assert_eq!(device.power, Some(Power::OnBattery));
        assert_eq!(device.battery, Some(91));
        assert_eq!(device.idle_off, Some(minutes(30)));
        assert_eq!(device.mic_muted, Some(false));
        assert_eq!(device.side_tone, Some(true));
        assert_eq!(device.side_tone_level, Some(100));
    }

    #[test]
    fn ii_core_wireless() {
        let fake = answering(
            1,
            &[
                (130, &[102, 130, 1, 0, 0]),
                (138, &[102, 138, 1, 0, 0]),
                (137, &[102, 137, 14, 200, 55]),
                (133, &[102, 133, 40, 0, 0]),
                (134, &[102, 134, 0, 0, 0]),
                (132, &[102, 132, 1, 0, 0]),
                // Signed, so 251 is -5, the lowest.
                (136, &[102, 136, 251, 0, 0]),
                (135, &[102, 135, 1, 0, 0]),
                (141, &[102, 141, 1, 0, 0]),
            ],
        );
        let device = read_state(&fake, (HP, 0x0995));
        assert_eq!(device.online, Some(true));
        assert_eq!(device.battery, Some(55));
        assert_eq!(device.idle_off, Some(minutes(40)));
        assert_eq!(device.side_tone, Some(true));
        assert_eq!(device.side_tone_level, Some(0));
        assert_eq!(device.playback_muted, Some(true));
        assert_eq!(device.noise_gate, Some(true));
    }

    #[test]
    fn iii_wireless_ignores_an_empty_battery_reply() {
        let fake = answering(
            1,
            &[
                (130, &[102, 130, 1, 0, 0]),
                (138, &[102, 138, 0, 0, 0]),
                (137, &[102, 137, 0, 0, 0]),
                (133, &[102, 133, 0, 0, 0]),
                (134, &[102, 134, 1, 0, 0]),
                (135, &[102, 135, 0, 0, 0]),
            ],
        );
        let device = read_state(&fake, (HP, 0x05B7));
        assert_eq!(device.online, Some(true));
        assert_eq!(device.battery, None);
        assert_eq!(device.idle_off, Some(minutes(0)));
        assert_eq!(device.mic_muted, Some(true));
        assert_eq!(device.playback_muted, Some(false));

        fake.report(&[102, 13, 14, 200, 71]);
        let mut listening = open(&fake, (HP, 0x05B7));
        listening.listen(Duration::ZERO).unwrap();
        let device = &listening.state();
        assert_eq!(device.battery, Some(71));
    }

    #[test]
    fn iii_s_wireless_queries_and_notifications() {
        let fake = answering(
            5,
            &[
                (0x02, &[12, 2, 3, 1, 0, 0x02, 2, 0]),
                (0x48, &[12, 2, 3, 1, 0, 0x48, 1, 0]),
                (0x06, &[12, 2, 3, 1, 0, 0x06, 83, 0]),
                (0x4B, &[12, 2, 3, 1, 0, 0x4B, 0x04, 0xB0]),
                // 255 means no value yet.
                (0x04, &[12, 2, 3, 1, 0, 0x04, 0xFF, 0]),
                (0x16, &[12, 2, 3, 1, 0, 0x16, 1, 0]),
                (0x14, &[12, 2, 3, 1, 0, 0x14, 1, 0]),
            ],
        );
        let mut device = open(&fake, (HP, 0x06BE));
        device.read_all().unwrap();
        let state = device.state().clone();
        assert_eq!(state.battery, Some(83));
        assert_eq!(state.idle_off, Some(minutes(20)));
        assert_eq!(state.mic_muted, None);
        assert_eq!(state.side_tone, Some(true));
        assert_eq!(state.voice_prompts, Some(true));

        for report in [
            [13, 0, 0, 0, 1, 40],
            [13, 0, 0, 0, 3, 1],
            [13, 0, 0, 0, 5, 0],
            [13, 0, 0, 0, 10, 0],
        ] {
            fake.report(&report);
        }
        let outcome = device.listen(Duration::ZERO).unwrap();
        assert_eq!(outcome, Heard::Changes);
        let state = &device.state();
        assert_eq!(state.battery, Some(40));
        assert_eq!(state.mic_muted, Some(true));
        assert_eq!(state.side_tone, Some(false));
        assert_eq!(state.power, Some(Power::OnBattery));
    }

    #[test]
    fn stinger_3() {
        let fake = answering(
            5,
            &[
                (0x02, &[0x0C, 2, 3, 1, 0, 0x02, 2]),
                (0x06, &[0x0C, 2, 3, 1, 0, 0x06, 83]),
                (0x4B, &[0x0C, 2, 3, 1, 0, 0x4B, 0x04, 0xB0]),
                (0x04, &[0x0C, 2, 3, 1, 0, 0x04, 0xFF]),
                (0x16, &[0x0C, 2, 3, 1, 0, 0x16, 1]),
            ],
        );
        for product in [0x01C6, 0x0DC5, 0x03C6] {
            let device = read_state(&fake, (HP, product));
            assert_eq!(device.online, Some(true));
            assert_eq!(device.battery, Some(83));
            assert_eq!(device.idle_off, Some(minutes(20)));
            assert_eq!(device.side_tone, Some(true));
            assert_eq!(device.mic_muted, None, "FF is not a value");
        }
        let mut device = open(&fake, (HP, 0x01C6));
        fake.report(&[0x0D, 2, 3, 0, 0x03, 1]);
        fake.report(&[0x0D, 2, 3, 0, 0x01, 12]);
        fake.report(&[0x0D, 2, 3, 0, 0x0A, 1]);
        device.listen(Duration::ZERO).unwrap();
        assert_eq!(device.state().mic_muted, Some(true));
        assert_eq!(device.state().battery, Some(12));
        assert_eq!(device.state().power, Some(Power::Charging));
    }

    #[test]
    fn flight_2() {
        let fake = answering(
            0,
            &[
                (0x52, &[0x53, 1, 1]),
                (0x50, &[0x51, 2, 64, 1]),
                (0x54, &[0x55, 2, 0x58, 0x02, 0]),
                (0x60, &[0x61, 2, 0, 0, 1, 0, 0, 0, 1]),
            ],
        );
        let device = read_state(&fake, (HP, 0x0AC1));
        assert_eq!(device.online, Some(true));
        assert_eq!(device.battery, Some(64));
        assert_eq!(device.power, Some(Power::Charging));
        assert_eq!(device.idle_off, Some(minutes(10)));
        assert_eq!(device.mic_muted, Some(true));
        assert_eq!(device.side_tone, Some(true));

        let mut device = open(&fake, (HP, 0x0CC1));
        fake.report(&[0xFB, 0x0D, 1]);
        fake.report(&[0xFB, 0x0E, 1]);
        fake.report(&[0x55, 2, 0xC0, 0x7A, 0x10]);
        device.listen(Duration::ZERO).unwrap();
        assert_eq!(device.state().mic_muted, Some(true));
        assert_eq!(device.state().side_tone, Some(false));
        assert_eq!(device.state().idle_off, Some(Duration::ZERO));
    }

    #[test]
    fn alpha_air() {
        let fake = answering(1, &[(6, &[0x20, 6, 1]), (5, &[0x20, 5, 0xFA])]);
        let device = read_state(&fake, (HP, 0x07D0));
        assert_eq!(device.side_tone, Some(true));
        assert_eq!(device.side_tone_level, Some(250));
    }

    #[test]
    fn flight_turns_voltage_into_a_level() {
        for (voltage, level, charging) in [
            ([0x0F, 0x00], Some(70), Power::OnBattery),
            ([0x01, 0x00], Some(5), Power::OnBattery),
            ([0x10, 0x10], Some(100), Power::OnBattery),
            ([0x10, 0x14], None, Power::Charging),
        ] {
            let fake = FakeHeadset::default();
            fake.on_write(move |_| vec![vec![33, 255, 5, voltage[0], voltage[1]]]);
            fake.report(&[0x65, 4, 0]);
            let device = read_state(&fake, (HP, 0x0E90));
            assert_eq!(device.battery, level, "{voltage:?}");
            assert_eq!(device.power, Some(charging));
            assert_eq!(device.mic_muted, Some(true));
        }
    }

    #[test]
    fn mix_2() {
        let fake = answering(
            5,
            &[
                (2, &[13, 2, 3, 1, 0, 2, 1]),
                (6, &[13, 2, 3, 1, 0, 6, 70]),
                (4, &[13, 2, 3, 1, 0, 4, 1]),
                (22, &[13, 2, 3, 1, 0, 22, 1]),
            ],
        );
        let device = read_state(&fake, (HP, 0x0FAE));
        assert_eq!(device.online, Some(true));
        assert_eq!(device.battery, Some(70));
        assert_eq!(device.mic_muted, Some(true));
        assert_eq!(device.side_tone, Some(true));
    }

    #[test]
    fn iii_wired_reads_side_tone_from_a_feature_report() {
        let fake = FakeHeadset::default();
        fake.on_write(|packet| vec![vec![0x20, packet[1], 1]]);
        let device = read_state(&fake, (HP, 0x089D));
        assert_eq!(device.side_tone, Some(true));
        assert!(device.can.side_tone && !device.can.side_tone_level);
    }

    #[test]
    fn stinger_core_skips_the_reply_to_the_previous_query() {
        let fake = FakeHeadset::default();
        fake.on_write(|packet| {
            let mut reply = vec![0; 64];
            reply[..6].copy_from_slice(&[255, 7, 1, 0xFE, packet[5], packet[4]]);
            if packet[5] == 0x0C {
                reply[9] = 3;
                reply[11..13].copy_from_slice(&3785u16.to_le_bytes());
            } else {
                reply[11] = 1;
            }
            vec![reply]
        });
        let device = read_state(&fake, (HYPERX, 0x170B));
        assert_eq!(device.online, Some(true));
        assert_eq!(device.battery, Some(50));
        assert!(!device.can.side_tone);
    }
}

mod changing {
    use super::*;

    #[test]
    fn alpha_wireless() {
        let packets = |event| packets_for((HP, 0x098D), event, 5);
        use Update::*;
        assert_eq!(packets(SideTone(true)), [[33, 187, 16, 1, 0]]);
        assert_eq!(packets(SideToneLevel(250)), [[33, 187, 17, 0, 18]]);
        assert_eq!(packets(SideToneLevel(0)), [[33, 187, 17, 255, 252]]);
        assert_eq!(packets(MicMuted(true)), [[33, 187, 21, 1, 0]]);
        assert_eq!(packets(VoicePrompts(false)), [[33, 187, 19, 0, 0]]);
        assert_eq!(packets(IdleOff(minutes(30))), [[33, 187, 18, 30, 0]]);
    }

    #[test]
    fn ii_wireless() {
        let packets = |event| {
            let packet = packets_for((HYPERX, 0x1718), event, 17).remove(0);
            (packet[14], packet[15], packet[16])
        };
        assert_eq!(packets(Update::SideTone(true)), (187, 25, 1));
        assert_eq!(packets(Update::IdleOff(minutes(20))), (187, 24, 20));
    }

    #[test]
    fn ii_wireless_dts() {
        let packets = |event| packets_for((HP, 0x018B), event, 5);
        use Update::*;
        assert_eq!(packets(SideTone(true)), [[6, 255, 187, 33, 1]]);
        assert_eq!(packets(SideToneLevel(125)), [[6, 255, 187, 35, 125]]);
        assert_eq!(packets(MicMuted(true)), [[6, 255, 187, 32, 1]]);
        assert_eq!(packets(IdleOff(minutes(10))), [[6, 255, 187, 34, 10]]);
    }

    #[test]
    fn ii_core_wireless_uses_its_whole_volume_range() {
        let packets = |event| packets_for((HP, 0x0995), event, 3);
        use Update::*;
        for (volume, level) in [(0, -5i8), (125, 0), (150, 1), (250, 5)] {
            assert_eq!(packets(SideToneLevel(volume)), [[102, 5, level as u8]]);
        }
        assert_eq!(packets(SideTone(true)), [[102, 1, 1]]);
        assert_eq!(packets(IdleOff(minutes(5))), [[102, 2, 5]]);
        assert_eq!(packets(MicMuted(true)), [[102, 3, 1]]);
        assert_eq!(packets(PlaybackMuted(true)), [[102, 4, 1]]);
        assert_eq!(packets(NoiseGate(true)), [[102, 15, 1]]);
    }

    #[test]
    fn iii_wireless() {
        let packets = |event| packets_for((HP, 0x05B7), event, 3);
        use Update::*;
        assert_eq!(packets(SideTone(true)), [[102, 1, 1]]);
        assert_eq!(packets(SideToneLevel(200)), [[102, 5, 200]]);
        assert_eq!(packets(IdleOff(minutes(5))), [[102, 2, 5]]);
        assert_eq!(packets(MicMuted(false)), [[102, 3, 0]]);
        assert_eq!(packets(PlaybackMuted(true)), [[102, 4, 1]]);
    }

    #[test]
    fn iii_s_wireless() {
        let packets = |event| packets_for((HP, 0x06BE), event, 8);
        use Update::*;
        assert_eq!(packets(SideTone(true)), [[12, 2, 3, 0, 0, 13, 1, 0]]);
        assert_eq!(packets(MicMuted(true)), [[12, 2, 3, 0, 0, 1, 1, 0]]);
        assert_eq!(packets(VoicePrompts(true)), [[12, 2, 3, 0, 0, 11, 1, 0]]);
        // 20 minutes are 1200 seconds, high byte first.
        assert_eq!(
            packets(IdleOff(minutes(20))),
            [[12, 2, 3, 0, 0, 0x4A, 0x04, 0xB0]]
        );
    }

    #[test]
    fn iii_s_wireless_limits_equalizer_gains() {
        let fake = FakeHeadset::default();
        let mut device = open(&fake, (HP, 0x06BE));
        device.send_equalizer(&[-3.5, 99.0]).unwrap();
        let sent: Vec<Vec<u8>> = fake.written().iter().map(|all| all[5..9].into()).collect();
        // -3.5 dB and 12 dB, in hundredths.
        assert_eq!(sent, [[0x5F, 0, 0xFE, 0xA2], [0x5F, 1, 0x04, 0xB0]]);
        let mut other = open(&fake, (HP, 0x05B7));
        assert!(other.send_equalizer(&[0.0]).is_err());
    }

    #[test]
    fn stinger_3_and_alpha_air() {
        let stinger = |event| packets_for((HP, 0x01C6), event, 8);
        assert_eq!(
            stinger(Update::SideTone(true)),
            [[0x0C, 2, 3, 0, 0, 0x0D, 1, 0]]
        );
        for (wanted, sent) in [(0, 0), (5, 10), (15, 20), (60, 30)] {
            let [high, low] = (sent * 60u16).to_be_bytes();
            assert_eq!(
                stinger(Update::IdleOff(minutes(wanted))),
                [[0x0C, 2, 3, 0, 0, 0x4A, high, low]]
            );
        }
        let air = |event| packets_for((HP, 0x07D0), event, 3);
        assert_eq!(air(Update::SideTone(true)), [[0x20, 0x86, 1]]);
        assert_eq!(air(Update::SideToneLevel(0)), [[0x20, 0x85, 0xC4]]);
        assert_eq!(air(Update::SideToneLevel(250)), [[0x20, 0x85, 0xFA]]);
    }

    #[test]
    fn flight_2_and_alpha_2_idle_time() {
        for product in [0x0AC1, 0x08BE] {
            let packets = |event| packets_for((HP, product), event, 7);
            assert_eq!(
                packets(Update::IdleOff(minutes(30))),
                [[0x54, 1, 1, 0, 0x08, 0x07, 0]]
            );
            assert_eq!(
                packets(Update::IdleOff(Duration::ZERO)),
                [[0x54, 1, 1, 0, 0xC0, 0x7A, 0x10]]
            );
        }
    }

    #[test]
    fn flight_2_only_changes_the_wanted_switch() {
        let fake = answering(0, &[(0x60, &[0x61, 2, 0, 0, 0, 9, 0, 0, 1, 7])]);
        open(&fake, (HP, 0x0AC1))
            .change(&Update::MicMuted(true))
            .unwrap();
        let written = fake.written();
        assert_eq!(
            written.last().unwrap()[..10],
            [0x60, 1, 1, 9, 0, 0, 1, 7, 0, 0]
        );
    }

    #[test]
    fn mix_2_and_cloud_iii_wired() {
        use Update::*;
        let mix = |event| packets_for((HP, 0x0FAE), event, 7);
        assert_eq!(mix(SideTone(true)), [[12, 2, 3, 0, 0, 13, 1]]);
        assert_eq!(mix(MicMuted(true)), [[12, 2, 3, 0, 0, 1, 1]]);
        let wired = |event| packets_for((HP, 0x089D), event, 3);
        assert_eq!(wired(SideTone(true)), [[0x20, 0x86, 1]]);
        assert_eq!(wired(SideTone(false)), [[0x20, 0x86, 0]]);
    }

    /// Everything is written at once, so the other settings must survive.
    #[test]
    fn alpha_2_keeps_its_other_audio_settings() {
        let fake = FakeHeadset::default();
        let mut stored = [9u8, 9, 9, 9, 0, 10, 8, 8, 0x80, 8, 8, 2];
        fake.on_write(move |packet| match packet[..2] {
            [0x60, 0x01] => {
                stored.copy_from_slice(&packet[2..14]);
                vec![]
            }
            [0x60, 0x02] => vec![[&[0x61, 0x02, 0, 0], &stored[..]].concat()],
            [0x52, 0x01] => vec![vec![0x53, 0x01, 1]],
            [0x50, 0x02] => vec![vec![0x51, 0x02, 64, 1]],
            _ => vec![],
        });
        let mut device = open(&fake, (HP, 0x08BE));
        device.change(&Update::SideTone(true)).unwrap();
        device.change(&Update::SideToneLevel(250)).unwrap();
        let sent = fake.written().pop().unwrap();
        assert_eq!(sent[2..14], [9, 9, 9, 9, 1, 20, 8, 8, 0x80, 8, 8, 2]);

        device.read_all().unwrap();
        let state = &device.state();
        assert_eq!(state.battery, Some(64));
        assert_eq!(state.side_tone, Some(true));
        assert_eq!(state.side_tone_level, Some(250));
        assert!(device.change(&Update::PlaybackMuted(true)).is_err());
    }

    #[test]
    fn alpha_2_changes_nothing_if_its_settings_are_unknown() {
        let fake = FakeHeadset::default();
        let mut device = open(&fake, (HP, 0x08BE));
        assert!(device.change(&Update::SideTone(true)).is_err());
        assert!(fake.written().iter().all(|packet| packet[..2] != [0x60, 1]));
    }

    #[test]
    fn alpha_s_toggles_only_when_needed() {
        const TOGGLE: u8 = 7;
        let fake = FakeHeadset::default();
        let mut on = false;
        fake.on_write(move |packet| {
            on ^= packet[10] == TOGGLE;
            let mut reply = packet.to_vec();
            reply[5] = 0x80;
            reply[14] = on as u8;
            vec![reply]
        });
        let toggles = || {
            let written = fake.written();
            written.iter().filter(|packet| packet[10] == TOGGLE).count()
        };
        let mut device = open(&fake, (HYPERX, 0x16ED));
        device.change(&Update::SideTone(true)).unwrap();
        assert_eq!(toggles(), 1);
        device.change(&Update::SideTone(true)).unwrap();
        assert_eq!(toggles(), 1);
        // The box takes no command until its last reply was read.
        fake.refuse_writes(1);
        device.change(&Update::SideTone(false)).unwrap();
        assert_eq!(toggles(), 2);
        assert!(device.change(&Update::MicMuted(true)).is_err());
    }

    #[test]
    fn unsupported_settings_are_refused_and_nothing_is_sent() {
        let fake = FakeHeadset::default();
        let mut device = open(&fake, (HYPERX, 0x170B));
        for event in [
            Update::SideTone(true),
            Update::Surround(true),
            Update::NoiseGate(true),
        ] {
            let error = device.change(&event).unwrap_err();
            assert!(error.contains("not support"), "{error}");
        }
        assert!(fake.written().is_empty());
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn dongles_without_output_reports_get_feature_reports() {
        let fake = FakeHeadset::default();
        fake.accept_only_feature_reports();
        let mut device = open(&fake, (HP, 0x098D));
        device.change(&Update::MicMuted(true)).unwrap();
        assert_eq!(fake.written()[0][..4], [33, 187, 21, 1]);
        fake.set_unplugged(true);
        let error = device.change(&Update::MicMuted(true)).unwrap_err();
        assert!(error.contains("Incorrect function"), "{error}");
    }

    #[test]
    fn a_failed_write_is_reported() {
        let fake = FakeHeadset::default();
        let mut device = open(&fake, (HP, 0x098D));
        fake.set_unplugged(true);
        let error = device.change(&Update::MicMuted(true)).unwrap_err();
        assert!(error.contains("microphone mute"), "{error}");
    }
}

mod connection {
    use super::*;

    #[test]
    fn a_headset_unplugged_halfway_keeps_its_settings_and_says_why() {
        for (ids, update) in [
            ((HP, 0x08BE), Update::SideToneLevel(100)),
            ((HYPERX, 0x16ED), Update::SideTone(true)),
            ((HP, 0x089D), Update::SideTone(true)),
        ] {
            let fake = FakeHeadset::default();
            let mut device = open(&fake, ids);
            fake.set_unplugged(true);
            let error = device.change(&update).unwrap_err();
            assert!(error.contains("not connected"), "{error}");
            assert_eq!(device.state().side_tone, None);
        }
        let mut device = open(&FakeHeadset::default(), (HP, 0x06BE));
        assert!(device
            .read_all()
            .unwrap_err()
            .to_string()
            .contains("not answer"));
    }

    #[test]
    fn an_answer_that_is_not_ready_is_asked_for_again() {
        let fake = FakeHeadset::default();
        let mut device = open(&fake, (HYPERX, 0x170B));
        // A stale answer to another question, until the timeout.
        fake.on_write(|_| vec![vec![255, 7, 1, 0xFE, 9, 9]]);
        assert!(matches!(device.read_all(), Err(HeadsetError::Silent)));
        assert_eq!(device.state().online, None);
    }

    const ALPHA: (u16, u16) = (HP, 0x098D);
    const CONNECTED: [u8; 4] = [33, 187, 36, 2];
    const DISCONNECTED: [u8; 4] = [33, 187, 36, 1];

    fn interface(fake: &FakeHeadset, (vendor, product): (u16, u16)) -> Candidate {
        fake.candidate(vendor, product)
    }

    #[test]
    fn probing_finds_the_interface_that_answers() {
        let refusing = FakeHeadset::default();
        refusing.refuse_writes(u32::MAX);
        let silent = FakeHeadset::default();
        let control = answering(2, &[(11, &[33, 187, 11, 78])]);
        let states = [&refusing, &silent, &control].map(|fake| interface(fake, ALPHA));
        let mut device = pick(states, true).unwrap();
        device.change(&Update::SideTone(true)).unwrap();
        assert_eq!(control.written().last().unwrap()[..4], [33, 187, 16, 1]);
        assert_eq!(silent.written().len(), 1);
    }

    #[test]
    fn without_probing_nothing_is_sent_to_the_first_interface() {
        let first = FakeHeadset::default();
        assert!(pick(vec![interface(&first, ALPHA)], false).is_some());
        assert!(first.written().is_empty());
    }

    #[test]
    fn interfaces_that_need_a_check_are_probed_on_every_system() {
        let silent = FakeHeadset::default();
        let states = vec![interface(&silent, (HP, 0x0FAE))];
        assert!(pick(states, false).is_none());
    }

    #[test]
    fn a_silent_headset_gives_an_error() {
        let fake = FakeHeadset::default();
        let mut device = open(&fake, ALPHA);
        assert!(matches!(device.read_all(), Err(HeadsetError::Silent)));
    }

    #[test]
    fn queries_stop_while_the_headset_is_off() {
        let fake = answering(2, &[(3, &[33, 187, 3, 1])]);
        let device = read_state(&fake, ALPHA);
        assert_eq!(device.online, Some(false));
        assert_eq!(fake.written().len(), 1);
    }

    #[test]
    fn each_power_cycle_is_counted() {
        let fake = FakeHeadset::default();
        let mut device = open(&fake, ALPHA);
        let mut listen = |reports: &[[u8; 4]]| {
            for report in reports {
                fake.report(report);
            }
            let outcome = device.listen(Duration::ZERO).unwrap();
            (outcome, device.power_ons().unwrap())
        };
        assert_eq!(listen(&[CONNECTED]), (Heard::CameOn, 1));
        assert_eq!(listen(&[]), (Heard::Nothing, 1));
        assert_eq!(listen(&[DISCONNECTED]), (Heard::Changes, 1));
        assert_eq!(listen(&[CONNECTED]), (Heard::CameOn, 2));
        // A quick off and on can come without a disconnect.
        assert_eq!(listen(&[CONNECTED]), (Heard::CameOn, 3));
    }

    #[test]
    fn queued_reports_are_read_together_and_the_last_one_counts() {
        let fake = FakeHeadset::default();
        for muted in [1, 0, 1] {
            fake.report(&[33, 187, 35, muted]);
        }
        let mut device = open(&fake, ALPHA);
        assert_eq!(device.listen(Duration::ZERO).unwrap(), Heard::Changes);
        let state = &device.state();
        assert_eq!(state.mic_muted, Some(true));
        let next = device.listen(Duration::ZERO).unwrap();
        assert_eq!(next, Heard::Nothing);
    }

    #[test]
    fn unplugging_is_noticed_while_listening() {
        let fake = FakeHeadset::default();
        let mut device = open(&fake, ALPHA);
        fake.set_unplugged(true);
        assert!(device.listen(Duration::ZERO).is_err());
    }

    #[test]
    fn refresh_after_an_equalizer_change_is_skipped_only_for_silent_headsets() {
        let silent = answering(2, &[(3, &[33, 187, 3, 2])]);
        let mut device = open(&silent, ALPHA);
        assert!(!device.answers_nothing());
        device.read_all().unwrap();
        assert!(device.answers_nothing());

        let talking = answering(2, &[(3, &[33, 187, 3, 2]), (11, &[33, 187, 11, 78])]);
        let mut device = open(&talking, ALPHA);
        device.read_all().unwrap();
        assert!(!device.answers_nothing());
    }
}

/// Firmware updates can change anything, so no report may crash the app.
#[test]
fn unknown_reports_never_crash_the_app() {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as u8
    };
    for profile in models::ALL {
        let heads = profile.reports.iter().cycle();
        for (round, layout) in heads.take(4000).enumerate() {
            let mut report: Vec<u8> = (0..profile::REPORT_SIZE).map(|_| random()).collect();
            // Get past the first checks now and then.
            if round % 3 > 0 {
                for &(at, byte) in layout.marks {
                    report[at] = byte;
                }
                let (codes, _) = &layout.codes[random() as usize % layout.codes.len()];
                report[layout.code] = codes[0];
            }
            profile.updates_in(&report);
        }
    }
}
