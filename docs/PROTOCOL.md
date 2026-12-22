# How the headsets talk

Notes on the USB HID packets of each headset. All bytes are hex and counted from 0, and packets are padded with zeros. The tables in `src/headset/models` are the same thing in code.

Things that hold for all of them:

- Send one query, wait 50 ms and read the answer before sending the next one. Answers can take up to a second, and other reports can show up first.
- Once the headset says it's off, stop asking. Only the dongle answers then.
- Some headsets report changes on their own ("Reports changes" below). Don't read everything from those more than once every 30 rounds, it can upset them. The others have to be asked.
- Headsets can reset their settings when they turn on, and then again a moment later.
- On Windows some dongles refuse output reports with "Incorrect function". Send the same packet as a feature report instead.
- A dongle shows up as several HID interfaces and only one takes commands. On Windows the app tries each with a query. On other systems it only does that for the models marked "try first", because it upsets the Cloud III S dongle.

Switches are 0 or 1. Power is 0 on battery, 1 charging, 2 full, and anything else is a fault. Finish is 0 black, 1 white, 2 black and red. Idle time is in minutes with 0 for never, unless it says otherwise.

The app doesn't use the pairing, microphone attached, finish and pairing key codes. They're here in case someone needs them.

## Cloud Alpha Wireless

64 bytes, `21 BB code value`. Reports changes, with report ID `21`.

| Value | Ask | Set | Reported |
| --- | --- | --- | --- |
| On, 2 when on | 03 | | 24 |
| Pairing | 04 | | |
| Side tone | 05 | 10 | 22 |
| Side tone gain, signed 16 bit, high byte first, -4 to 18 dB | 06 | 11 | |
| Idle time | 07 | 12 | |
| Microphone attached | 08 | | |
| Voice prompts | 09 | 13 | |
| Microphone muted | 0A | 15 | 23 |
| Battery percent | 0B | | 25 |
| Power | 0C | | 26 |
| Finish | 0E | | |

Set packets are answered with the same code.

## Cloud Flight Wireless

64 bytes. Reports changes. It never says it's off, so the app assumes it's on.

- `21 FF 05` asks for the battery. The answer repeats that, followed by the voltage in mV, high byte first. At 4116 mV or more it's charging. Below that, the voltage maps to steps of 5 percent.
- `64 01` and `64 03`: the headset turned on.
- `65 04`: microphone muted. Other values: not muted.

## Cloud II Wireless, Cloud Flight S (vendor 0951)

62 bytes, `06 00 02 00 9A 00 00 68 4A 8E 0A 00 00 00 BB code value`. Has to be asked, and is assumed to be on. Some units only wake up if you read input report `06` before each packet. Others refuse that read, which is fine.

| Value | Ask | Set | Answer code |
| --- | --- | --- | --- |
| On, 1 or 4 when on, 2 pairing | | | 01 |
| Microphone muted | 01 | | 08 |
| Battery percent, in byte 7 | 02 | | 02 |
| Power | 03 | | 03 |
| Idle time | 1A | 18 | 1A |
| Side tone | | 19 | 19 |

Answers read `0B .. BB code value`. To ask for surround sound, send `06 00 00 00 FF 00 00 68 4A 8E`. The answer starts with `0A` and has the state in bit 1 of byte 2.

## Cloud II Wireless DTS, Cloud Stinger 2 Wireless (vendor 03F0)

20 bytes, `06 FF BB code value`. Reports changes, with report ID `21`. Assumed to be on.

| Value | Ask | Set |
| --- | --- | --- |
| On, 1 or 4 when on | don't! | |
| Battery percent, in byte 7 | 02 | |
| Power | 03 | |
| Microphone muted | 05 | 20 |
| Side tone | 06 | 21 |
| Idle time | 07 | 22 |
| Microphone attached | 08 | |
| Pairing | 09 | |
| Side tone volume, 0 to 250 | 0B | 23 |

Never ask whether it's on (code `01`). That resets the headset and unmutes the microphone.

## Cloud II Core Wireless and Cloud III Wireless

`66 code value`. 64 bytes for the Core, which is assumed to be on, and 62 for the III. Both report changes.

| Value | Ask | Set | Reported | Models |
| --- | --- | --- | --- | --- |
| Pairing | 81 | | | Core |
| On | 82 | | 0B | both |
| Pairing key, 16 bytes; reset needed unless all zero | 83 | | | III |
| Side tone | 84 | 01 | 09 | both, but the III never reports it |
| Idle time | 85 | 02 | | both |
| Microphone muted | 86 | 03 | 0A | both |
| Playback muted | 87 | 04 | | both |
| Side tone volume | 88 | 05 | | Core: signed steps from -5 to 5. III: 0 to 250, never reported |
| Battery percent, in byte 4 | 89 | | 0D | both |
| Power | 8A | | 0C | both |
| Microphone attached | 8C | | 07 | Core |
| Noise gate | 8D | 0F | | Core |
| Finish | 8F | | | III |

If bytes 2 and 3 of a battery report are both zero, ignore the level.

## Cloud III S Wireless

64 bytes. Ask with `0C 02 03 01 00 code`, set with `0C 02 03 00 00 code value`. Reports changes.

| Value | Ask | Set | Reported |
| --- | --- | --- | --- |
| On, 2 when on; reported as 1 | 02 | | 0C |
| Microphone muted | 04 | 01 | 03 |
| Battery percent | 06 | | 01 |
| Voice prompts | 14 | 0B | |
| Side tone | 16 | 0D | 05 |
| Power | 48 | | 0A |
| Idle time in seconds, high byte first | 4B | 4A | |
| Finish | 4D | | |
| Equalizer band 0 to 9, then its gain in 0.01 dB, signed 16 bit, high byte first, up to 12 dB either way | | 5F | |

Answers have the code in byte 5 and the value in byte 6; `FF` means unknown. Reports it sends on its own start with `0D` and have the code in byte 4 and the value in byte 5. A report starting with `05` has the mute state in bit 1 of byte 1. Wait 3 ms between equalizer bands.

## Cloud Stinger 3 Wireless

Works like the Cloud III S, on usage page 01C0, usage 0001. It has on, microphone muted, battery, side tone, idle time and finish, with the same codes. The mute state can only be read. Idle time has to be 0, 600, 1200 or 1800 seconds. It reports codes `01`, `03`, `0A` and `0C`.

## Cloud MIX 2

64 bytes, try first. Ask with `0C 02 03 01 00 code`, set with `0C 02 03 00 00 code value`. Reports changes.

| Value | Ask | Set | Reported |
| --- | --- | --- | --- |
| On | 02 | | 04 |
| Microphone muted | 04 | 01 | 03 |
| Battery percent | 06 | | 01 |
| Side tone | 16 | 0D | |

Answers read `0D 02 03 01 00 code value`. Reports it sends on its own read `0C 02 03 00 code value`.

## Cloud Alpha 2 Wireless and Cloud Flight 2

64 bytes, usage FF00 on usage page FF13 for the Alpha 2 and FF90 for the Flight 2. Reports changes.

- `52 01` asks whether it's on, answered with `53 01 value`. Changes arrive as `FB 0A value`.
- `50 02` asks for the battery, answered with `51 02 percent charging`.
- `54 02 01` asks for the idle time, answered with `55 02` and the seconds in 3 bytes, low byte first. `54 01 01 00` and the seconds set it to 10, 20 or 30 minutes. Never is 1080000 seconds.
- `60 02` asks for the audio settings, answered with `61 02 .. ..` and a block of 12 bytes from byte 4. Block byte 0 is microphone mute, byte 4 side tone, byte 5 its volume from 0 to 20, byte 11 the preset from 1 to 3. The Flight 2 only uses bytes 0 and 4.
- `FB 0D value` reports the microphone mute, and `FB 0E value` whether side tone is muted, so 0 means it's on.
- `60 01` and the 12 bytes write the block. Always read it first and only change what you need, because the base station changes it too.

## Instant Pair receiver

One receiver (03F0:01BF, usage FF00 on usage page FF90) for up to three devices, each in a slot from 1 to 3. The packets are the ones above, with the slot number in the top two bits of byte 1. So `50 02` for slot 2 is `50 82`, and the answer starts with `51 82`. Without a slot number, you're talking to the receiver.

- `70 02` asks what is paired, answered with `71 02 mode` and 8 bytes per slot from byte 3: kind, status, vendor, product and firmware, the last three with 2 bytes each, low byte first. Status is 0 off, 1 connected, 2 never paired.
- `FB 14 mode connected vendor product` with a slot number says that a device came or went.

The headsets are 05BE for the Cloud III S and 0BC1 for the Cloud Flight 2. Both use the audio settings block like the Flight 2 does. On the Cloud III S, `FB 0E` is 1 when side tone is on, the other way around.

All of this comes from reading NGENUITY. Nobody has tried it on a real receiver yet.

## Cloud Alpha S

This is the wired USB control box. 62 bytes, usage page FF13, usage 0001. Has to be asked, and is assumed to be on.

`06 00 01 00 9B 00 00 68 4A 8E command`. Command `09` asks for the state and `07` toggles side tone. You can't set side tone directly.

The answer is input report `06` of 64 bytes, ready after 100 ms or more, with `9B` in byte 4 and bit 7 of byte 5 set. Side tone is bit 0 of byte 14, mute is bit 1. Surround sound is bit 1 of byte 12. The box won't take another command until you've read its last answer.

## Cloud III, wired, and Cloud Alpha Air

Feature reports with ID `20`, 62 bytes, try first. Has to be asked, and is assumed to be on. `20 06` asks for side tone. After 500 ms, read feature report `20` (64 bytes) and look at byte 2. `20 86 value` sets it.

On the Alpha Air, `20 05` asks for the side tone volume and `20 85 value` sets it, in dB from -60 to -6 as a signed byte.

## Cloud Stinger Core Wireless

Feature reports with ID `FF`, 64 bytes, try first. Has to be asked.

- `FF 07 00 FD 04 00 00 02 82 03 05 29 0F 00 00 03 68 10` asks whether it's on. Byte 11 of the answer is 1 if so.
- `FF 07 00 FD 04 0C F1 02 01 04 F0 0C` asks for the battery. Byte 9 of the answer is 3 on battery, 5 charging, 6 full. Bytes 11 and 12 are the voltage in mV, low byte first.

The dongle repeats its last answer until a new one is ready. A new one has something other than 0 in byte 2, `FE` in byte 3, and bytes 4 and 5 of the query in reverse order.

## Bluetooth (Linux only)

The Airoha chip in the headset speaks RACE, its vendor protocol, over GATT. Reading works fine. Writing does too, but the chip forgets it all when the headset reconnects, so the app doesn't bother. Use a single subscription for everything, because the service stops answering after too many new ones.
