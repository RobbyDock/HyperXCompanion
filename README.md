<div align="center">

<p><img src=".github/assets/hero.webp" alt="HyperXCompanion: eight HyperX headsets, each with its own panel above the tray" width="100%"></p>

<h1>HyperXCompanion</h1>

<p>Your HyperX headset, in the tray.</p>

<a href="https://github.com/RobbyDock/HyperXCompanion/releases/latest"><img src=".github/assets/button-download.svg" alt="Download the latest version" height="52"></a> <a href="#-which-headsets"><img src=".github/assets/button-headsets.svg" alt="Which headsets?" height="52"></a>

[![Latest version](https://img.shields.io/github/v/release/RobbyDock/HyperXCompanion?style=flat-square&label=version&color=e8364f)](https://github.com/RobbyDock/HyperXCompanion/releases/latest) [![CI](https://github.com/RobbyDock/HyperXCompanion/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/RobbyDock/HyperXCompanion/actions/workflows/ci.yml) ![Windows, macOS and Linux](https://img.shields.io/badge/runs_on-Windows_%7C_macOS_%7C_Linux-e8364f?style=flat-square) ![Written in Rust](https://img.shields.io/badge/built_with-Rust-8c62be?style=flat-square) ![No account, no tracking](https://img.shields.io/badge/account_and_tracking-none-22b365?style=flat-square) ![MIT license](https://img.shields.io/badge/license-MIT-555?style=flat-square) ![Unofficial](https://img.shields.io/badge/unofficial-not_affiliated_with_HyperX-555?style=flat-square)

</div>

---

HyperXCompanion is a small tray app for HyperX headsets. It shows the battery, lets you change the headset's settings and puts them back when the headset forgets them. You don't need NGENUITY or an account, and the download is about 5 MB.

## ✨ What it does

| | Feature | Details |
|---|---|---|
| 🎧 | **Remembers your settings** | Side tone, its volume, voice prompts and idle time go back to how you left them whenever the headset turns on. |
| 🔋 | **Battery in the tray** | The bar under the icon is the charge. Point at it for the exact number. On Windows 11 the icon starts out next to the clock, not behind the arrow. |
| 🪫 | **Low battery warning** | One notification at 20 percent and another at 10. |
| 🎙️ | **Mute that Discord understands** | The headset's mute button also presses a key, so [Discord can follow it](#-muting-discord). |
| 😴 | **Turns off when idle** | Pick how long the headset waits before it shuts down. |
| 🖥️ | **Looks at home** | The panel follows the style of Windows, macOS or GNOME, light or dark. |

You only see the settings your headset has.

<p align="center"><img src=".github/assets/systems.png" alt="The panel on Windows, macOS and GNOME" width="100%"></p>

## 🎧 Which headsets?

I only own the Cloud Alpha Wireless, so that's the one I've tested for real. The rest is built from how each headset talks over USB using the same methodology I applied to the Cloud Alpha Wireless.

| | Headset | Battery | Side tone | Mute from the app | Idle time |
|---|---|:-:|:-:|:-:|:-:|
| ✅ | **Cloud Alpha Wireless** | ✓ | ✓ volume | ✓ | ✓ |
| 👍 | Cloud III Wireless | ✓ | ✓ volume | ✓ | ✓ |
| 👍 | Cloud III S Wireless | ✓ | ✓ | ✓ | ✓ |
| 👍 | Cloud II Core Wireless | ✓ | ✓ volume | ✓ | ✓ |
| 👍 | Cloud II Wireless | ✓ | ✓ | newer ones | ✓ |
| 👍 | Cloud Stinger 2 Wireless | ✓ | ✓ volume | ✓ | ✓ |
| 👍 | Cloud Flight S | ✓ | ✓ | | ✓ |
| 👍 | Cloud Flight Wireless | ✓ | | | |
| 🧪 | Cloud Flight 2 | ✓ | ✓ | ✓ | ✓ |
| 🧪 | Cloud Stinger 3 Wireless | ✓ | ✓ | | ✓ |
| 🧪 | Cloud Alpha 2 Wireless | ✓ | ✓ volume | | ✓ |
| 🧪 | Cloud MIX 2 | ✓ | ✓ | ✓ | |
| 🧪 | Cloud Stinger Core Wireless | ✓ | | | |
| 🧪 | Cloud Alpha Air, wired | | ✓ volume | | |
| 🧪 | Cloud III and Cloud Alpha S, wired | | ✓ | | |

✅ tested &nbsp; 👍 should work &nbsp; 🧪 might work

> [!TIP]
> Have one of these? Please [open an issue](../../issues) and tell me how it went, even if everything worked. My notes on how they all talk are in [PROTOCOL.md](docs/PROTOCOL.md).

Have a headset that isn't listed and want me to support it? [Open an issue](../../issues) and tell me more!

## 🚀 Get started

| | Download | Needs |
|---|---|---|
| 🪟 | [**HyperXCompanion.exe**](https://github.com/RobbyDock/HyperXCompanion/releases/latest/download/HyperXCompanion.exe) | Windows 10 or 11, 64-bit |
| 🍎 | [**HyperXCompanion-macOS.zip**](https://github.com/RobbyDock/HyperXCompanion/releases/latest/download/HyperXCompanion-macOS.zip) | macOS 11 or newer, Apple silicon or Intel |
| 🐧 | [**HyperXCompanion-Linux-x86_64.tar.gz**](https://github.com/RobbyDock/HyperXCompanion/releases/latest/download/HyperXCompanion-Linux-x86_64.tar.gz) | 64-bit, Ubuntu 22.04 or anything newer |

1. **Put it somewhere it can stay,** like a folder of its own on Windows or Applications on a Mac. There's no installer.
2. **Open it** and look for the headset in your tray.
3. **Click the icon** to open the panel.

<p align="center"><img src=".github/assets/demo.gif" alt="Opening the panel from the tray and changing the side tone"></p>

> [!NOTE]
> The app isn't signed, because certificates cost money every year. Windows may say it protected your PC. Choose **More info**, then **Run anyway**. On a Mac, try to open it once, then go to **System Settings > Privacy & Security** and choose **Open Anyway**.

It adds itself to your startup apps the first time. There's a switch for that in the panel. To update, quit the app and replace the file with the new one. To remove it, turn off that switch, quit and delete the file.

<details>
<summary><b>🐧 On Linux</b></summary>

<br>

Unpack the download and run `hyperx-companion`. The app needs a udev rule to reach the headset without root, and offers to install it when you start it. To do it by hand:

```sh
sudo cp 99-hyperx-companion.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

Then replug the dongle.

GNOME needs the AppIndicator extension for tray icons, which Ubuntu already has. A single click opens the menu there, a double click opens the panel.

`--follow-headset` switches your sound to the headset when it turns on, and back when it turns off.

Without the dongle, over Bluetooth, you can see the battery but not change anything.

</details>

<details>
<summary><b>🎚️ Equalizer on the Cloud III S</b></summary>

<br>

Build with `--features eq-support`. For your own presets, put them in the `presets` folder next to `settings.json`, one file each. Ten bands from 32 Hz to 16 kHz, in dB, up to 12 either way:

```json
{ "name": "My preset", "bands": [3, 2, 0, 0, 0, 0, 0, 1, 2, 3] }
```

</details>

<details>
<summary><b>🛠️ Build it yourself</b></summary>

<br>

Install [Rust](https://rustup.rs). Debian and Ubuntu also need `libdbus-1-dev` and `libudev-dev`. Then run this in the project folder:

```sh
cargo build --release
```

The app ends up in `target/release`.

</details>

<details>
<summary><b>⚙️ Settings and options</b></summary>

<br>

Your settings are in `%APPDATA%\HyperXCompanion` on Windows, `~/Library/Application Support/HyperXCompanion` on macOS and `~/.config/HyperXCompanion` on Linux.

`--battery-warning false` turns off the low battery warning. `--help` lists the other options.

</details>

## 🔇 Muting Discord

When you mute the headset, the app presses F20, or MicMute on Linux.

1. In Discord, add a **Toggle Mute** keybind.
2. Press the headset's mute button while it's recording.

If the two end up opposite, mute Discord once by hand. A Mac asks for accessibility access the first time you open the app. It only needs that to press the key, so you can say no if you skip this part.

## 📝 Notes

- I'm not affiliated with HyperX or HP. The product names and photos are theirs.
- The code is under the [MIT license](LICENSE). The libraries it uses have [their own](THIRD_PARTY_LICENSES.txt).
