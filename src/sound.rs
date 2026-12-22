//! Moves the sound to the headset when it comes on, and back when it goes off.

use std::{
    io,
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

use crate::{headset::HeadsetState, trace};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Output {
    name: String,
    vendor: Option<u16>,
    product: Option<u16>,
}

/// Takes `0x03f0`, `"0x03f0"` or `03f0`.
fn hex(text: &str) -> Option<u16> {
    let text = text.trim().trim_matches('"');
    let digits = ["0x", "0X"]
        .iter()
        .find_map(|prefix| text.strip_prefix(prefix))
        .unwrap_or(text);
    u16::from_str_radix(digits, 16).ok()
}

/// Parses `pactl list sinks`, in English.
fn outputs_in(listing: &str) -> Vec<Output> {
    let mut outputs: Vec<Output> = Vec::new();
    for line in listing.lines() {
        if line.starts_with("Sink #") {
            outputs.push(Output::default());
            continue;
        }
        let Some(output) = outputs.last_mut() else {
            continue;
        };
        let line = line.trim();
        if let Some(name) = line.strip_prefix("Name:") {
            output.name = name.trim().to_string();
            continue;
        }
        let Some((key, value)) = line.split_once(" =") else {
            continue;
        };
        match key {
            "device.vendor.id" => output.vendor = hex(value),
            "device.product.id" => output.product = hex(value),
            // Like "USB03f0:098d". The device IDs win over this.
            "alsa.components" => {
                let usb = value.trim().trim_matches('"').strip_prefix("USB");
                if let Some((vendor, product)) = usb.and_then(|ids| ids.split_once(':')) {
                    output.vendor = output.vendor.or(hex(vendor));
                    output.product = output.product.or(hex(product));
                }
            }
            _ => {}
        }
    }
    outputs.retain(|output| !output.name.is_empty());
    outputs
}

trait SoundServer {
    fn outputs(&self) -> io::Result<Vec<Output>>;
    fn default_output(&self) -> Option<String>;
    /// Also moves what is playing.
    fn use_output(&mut self, name: &str) -> io::Result<()>;
}

/// Works for PulseAudio and PipeWire.
pub struct Pactl;

/// Forces English, since the output gets parsed.
pub(crate) fn pactl(arguments: &[&str]) -> io::Result<String> {
    let run = Command::new("pactl")
        .env("LC_ALL", "C")
        .args(arguments)
        .output()?;
    if !run.status.success() {
        let what = arguments.first().copied().unwrap_or_default();
        return Err(io::Error::other(format!(
            "pactl {what} exited with {}",
            run.status
        )));
    }
    Ok(String::from_utf8_lossy(&run.stdout).into_owned())
}

impl SoundServer for Pactl {
    fn outputs(&self) -> io::Result<Vec<Output>> {
        pactl(&["list", "sinks"]).map(|listing| outputs_in(&listing))
    }

    fn default_output(&self) -> Option<String> {
        let name = pactl(&["get-default-sink"]).ok()?;
        Some(name.trim().to_string()).filter(|name| !name.is_empty())
    }

    fn use_output(&mut self, name: &str) -> io::Result<()> {
        pactl(&["set-default-sink", name])?;
        let streams = pactl(&["list", "short", "sink-inputs"]).unwrap_or_default();
        for stream in streams
            .lines()
            .filter_map(|line| line.split_whitespace().next())
        {
            let _ = pactl(&["move-sink-input", stream, name]);
        }
        Ok(())
    }
}

pub struct SoundRouter<Server = Pactl> {
    server: Server,
    enabled: Arc<AtomicBool>,
    /// What to use while the headset is off.
    fallback: Option<String>,
    /// What was in use before the headset came on.
    before_headset: Option<String>,
    was_online: Option<bool>,
    was_enabled: bool,
}

impl SoundRouter {
    pub fn new(enabled: Arc<AtomicBool>, fallback: Option<String>) -> Self {
        Self::using(Pactl, enabled, fallback)
    }
}

#[allow(private_bounds)]
impl<Server: SoundServer> SoundRouter<Server> {
    fn using(server: Server, enabled: Arc<AtomicBool>, fallback: Option<String>) -> Self {
        let was_enabled = enabled.load(Ordering::Relaxed);
        Self {
            server,
            enabled,
            fallback,
            before_headset: None,
            was_online: None,
            was_enabled,
        }
    }

    /// Whether the option changed since the last [`Self::sync`].
    pub fn was_toggled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed) != self.was_enabled
    }

    pub fn sync(&mut self, headset: &HeadsetState) {
        let Some(online) = headset.online else {
            return;
        };
        let toggled = self.was_toggled();
        self.was_enabled ^= toggled;
        let enabled = self.was_enabled;
        let switched_on = toggled && enabled;
        let before = self.was_online.replace(online);
        if (before == Some(online) && !switched_on) || !enabled {
            return;
        }
        let outputs = match self.server.outputs() {
            Ok(outputs) => outputs,
            Err(_error) => {
                trace!("Not switching the sound: the outputs can't be listed: {_error}");
                return;
            }
        };
        let ids = (Some(headset.vendor), Some(headset.product));
        let Some(own) = outputs
            .iter()
            .find(|output| (output.vendor, output.product) == ids)
        else {
            trace!(
                "Not switching the sound: no output belongs to USB {:04x}:{:04x}",
                headset.vendor,
                headset.product
            );
            return;
        };
        let current = self.server.default_output();
        let on_headset = current.as_deref() == Some(own.name.as_str());
        if online {
            if !on_headset {
                if current.is_some() {
                    self.before_headset = current;
                }
                trace!("The headset came on; the sound moves to {}", own.name);
                if let Err(error) = self.server.use_output(&own.name) {
                    eprintln!("Could not move the sound to the headset: {error}");
                }
            }
        } else if on_headset {
            let usable = |name: &&str| *name != own.name && outputs.iter().any(|o| o.name == *name);
            let target = [self.fallback.as_deref(), self.before_headset.as_deref()]
                .into_iter()
                .flatten()
                .find(usable)
                .or_else(|| {
                    outputs
                        .iter()
                        .map(|o| o.name.as_str())
                        .find(|name| *name != own.name)
                });
            match target {
                Some(target) => {
                    trace!("The headset went off; the sound moves to {target}");
                    if let Err(error) = self.server.use_output(target) {
                        eprintln!("Could not move the sound off the headset: {error}");
                    }
                }
                None => trace!("The headset went off, but there is no other output"),
            }
        } else if before.is_none() || switched_on {
            // The headset is off, so remember what is in use.
            if current.is_some() {
                self.before_headset = current;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outputs_and_their_usb_ids_are_read() {
        let listing = "\
Sink #1
\tDriver: PipeWire
\tName: alsa_output.pci-0000_0c_00.4.analog-stereo
\tProperties:
\t\tdevice.description = \"Family 17h HD Audio Controller Analog Stereo\"
Sink #2
\tDriver: PipeWire
\tName: alsa_output.usb-HP_HyperX_Cloud_Alpha_Wireless-00.analog-stereo
\tProperties:
\t\tdevice.vendor.id = \"03f0\"
\t\tdevice.product.id = \"0x098d\"
Sink #3
\tDriver: PipeWire
\tName: alsa_output.usb-Generic_USB_Speakers-00.analog-stereo
\tProperties:
\t\talsa.components = \"USB0d8c:0014\"
";
        let output = |name: &str, vendor, product| Output {
            name: name.into(),
            vendor,
            product,
        };
        assert_eq!(
            outputs_in(listing),
            [
                output("alsa_output.pci-0000_0c_00.4.analog-stereo", None, None),
                output(
                    "alsa_output.usb-HP_HyperX_Cloud_Alpha_Wireless-00.analog-stereo",
                    Some(0x03f0),
                    Some(0x098d)
                ),
                output(
                    "alsa_output.usb-Generic_USB_Speakers-00.analog-stereo",
                    Some(0x0d8c),
                    Some(0x0014)
                ),
            ]
        );
    }

    const HEADSET: &str = "headset";

    struct FakeServer {
        outputs: Vec<&'static str>,
        default: String,
    }

    impl SoundServer for FakeServer {
        fn outputs(&self) -> io::Result<Vec<Output>> {
            let output = |name: &&str| {
                let ours = *name == HEADSET;
                Output {
                    name: name.to_string(),
                    vendor: ours.then_some(0x03F0),
                    product: ours.then_some(0x098D),
                }
            };
            Ok(self.outputs.iter().map(output).collect())
        }
        fn default_output(&self) -> Option<String> {
            Some(self.default.clone())
        }
        fn use_output(&mut self, name: &str) -> io::Result<()> {
            self.default = name.to_string();
            Ok(())
        }
    }

    fn switcher(enabled: bool, fallback: Option<&str>) -> SoundRouter<FakeServer> {
        let server = FakeServer {
            outputs: vec!["monitor", HEADSET, "speakers"],
            default: "speakers".into(),
        };
        SoundRouter::using(
            server,
            Arc::new(enabled.into()),
            fallback.map(str::to_string),
        )
    }

    /// Turns the headset on or off. Returns the output used after that.
    fn output_after(switcher: &mut SoundRouter<FakeServer>, online: bool) -> String {
        let mut headset = HeadsetState::new(0x03F0, 0x098D, None);
        headset.online = Some(online);
        switcher.sync(&headset);
        switcher.server.default.clone()
    }

    #[test]
    fn the_sound_follows_the_headset_and_goes_back() {
        let mut switcher = switcher(true, None);
        assert_eq!(output_after(&mut switcher, true), HEADSET);
        assert_eq!(output_after(&mut switcher, false), "speakers");
    }

    #[test]
    fn the_chosen_fallback_wins_unless_it_is_gone() {
        let mut available = switcher(true, Some("monitor"));
        output_after(&mut available, true);
        assert_eq!(output_after(&mut available, false), "monitor");

        let mut missing = switcher(true, Some("unplugged"));
        output_after(&mut missing, true);
        assert_eq!(output_after(&mut missing, false), "speakers");
    }

    #[test]
    fn an_output_the_user_picked_is_kept() {
        let mut switcher = switcher(true, None);
        output_after(&mut switcher, true);
        switcher.server.default = "monitor".into();
        assert_eq!(output_after(&mut switcher, true), "monitor");
        assert_eq!(output_after(&mut switcher, false), "monitor");
    }

    #[test]
    fn nothing_moves_without_a_headset_output_or_another_output() {
        let mut unknown = switcher(true, None);
        unknown.server.outputs = vec!["monitor", "speakers"];
        assert_eq!(output_after(&mut unknown, true), "speakers");

        let mut alone = switcher(true, Some("monitor"));
        alone.server.outputs = vec![HEADSET];
        assert_eq!(output_after(&mut alone, true), HEADSET);
        assert_eq!(output_after(&mut alone, false), HEADSET);
    }

    #[test]
    fn an_unknown_headset_state_changes_nothing() {
        let mut switcher = switcher(true, None);
        switcher.sync(&HeadsetState::new(0x03F0, 0x098D, None));
        assert_eq!(switcher.server.default, "speakers");
        assert_eq!(output_after(&mut switcher, false), "speakers");
        assert_eq!(output_after(&mut switcher, true), HEADSET);
        assert_eq!(output_after(&mut switcher, false), "speakers");
    }

    #[test]
    fn switching_the_option_on_works_at_once() {
        let mut switcher = switcher(false, None);
        assert_eq!(output_after(&mut switcher, true), "speakers");
        switcher.enabled.store(true, Ordering::Relaxed);
        assert!(switcher.was_toggled());
        assert_eq!(output_after(&mut switcher, true), HEADSET);
        assert!(!switcher.was_toggled());
    }
}
