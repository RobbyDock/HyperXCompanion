#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod tray;

use std::{sync::mpsc, time::Duration};

use clap::{ArgAction, Parser};
use hyperx_companion::{headset, monitor::Monitor, settings::SettingsKeeper, LOG_TRAFFIC};
use tray::{indicator, PanelApp, UserEvent};
use winit::{
    error::EventLoopError,
    event_loop::{ControlFlow, EventLoop},
};

/// Battery and settings of HyperX headsets, in the tray.
#[derive(Debug, Parser)]
#[command(name = env!("CARGO_PKG_NAME"), version)]
struct Arguments {
    /// Seconds between full reads of the headset
    #[arg(long, default_value_t = 3)]
    read_interval: u64,

    /// Press the system mute key when the headset mutes or unmutes
    #[arg(long, default_value_t = true, action = ArgAction::Set)]
    mute_key: bool,

    /// Print the traffic to and from the headset
    #[arg(short, long)]
    verbose: bool,

    /// Warn when the battery is at 20 and 10 percent
    #[arg(long, default_value_t = true, action = ArgAction::Set)]
    battery_warning: bool,

    /// Draw the tray battery bar without colors
    #[arg(long)]
    plain_icon: bool,

    /// Move the sound to the headset when it turns on, and back when it turns off
    #[cfg(target_os = "linux")]
    #[arg(
        long,
        default_value_t = false,
        default_missing_value = "true",
        num_args = 0..=1,
        action = ArgAction::Set
    )]
    follow_headset: bool,

    /// Output to use when the headset turns off. Default: the output used before it
    #[cfg(target_os = "linux")]
    #[arg(long, value_name = "NAME")]
    fallback_output: Option<String>,
}

fn event_loop() -> Result<EventLoop<UserEvent>, EventLoopError> {
    let mut builder = EventLoop::with_user_event();
    #[cfg(target_os = "macos")]
    {
        use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
        // No Dock icon
        builder.with_activation_policy(ActivationPolicy::Accessory);
    }
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_some_and(|display| !display.is_empty()) {
        use winit::platform::x11::EventLoopBuilderExtX11;
        // Wayland apps can't place their window next to the tray, so prefer XWayland.
        builder.with_x11();
    }
    builder.build()
}

fn main() {
    #[cfg(target_os = "linux")]
    hyperx_companion::udev::check();
    let arguments = Arguments::parse();
    let _ = LOG_TRAFFIC.set(arguments.verbose);

    let event_loop = match event_loop() {
        Ok(event_loop) => event_loop,
        Err(error) => {
            eprintln!("HyperXCompanion needs a desktop to run on: {error}");
            std::process::exit(1);
        }
    };
    event_loop.set_control_flow(ControlFlow::Wait);
    let (sender, commands) = mpsc::channel();

    #[cfg(target_os = "linux")]
    let follow_headset = std::sync::Arc::new(arguments.follow_headset.into());
    let options = indicator::Options {
        monochrome: arguments.plain_icon,
        #[cfg(target_os = "linux")]
        follow_headset: std::sync::Arc::clone(&follow_headset),
    };
    let mut app = PanelApp::new(
        sender,
        event_loop.create_proxy(),
        options,
        arguments.battery_warning,
    );

    let proxy = event_loop.create_proxy();
    std::thread::spawn(move || {
        #[cfg(target_os = "linux")]
        let hooks = hyperx_companion::system::LinuxHooks::new(
            arguments.mute_key,
            follow_headset,
            arguments.fallback_output,
        );
        #[cfg(not(target_os = "linux"))]
        let hooks = hyperx_companion::system::MuteKey::new(arguments.mute_key);
        let publish = move |state| {
            let _ = proxy.send_event(UserEvent::Device(state));
        };
        Monitor::new(
            commands,
            Duration::from_secs(arguments.read_interval),
            SettingsKeeper::load(),
            hooks,
            publish,
        )
        .run(headset::find);
    });

    if let Err(error) = event_loop.run_app(&mut app) {
        eprintln!("HyperXCompanion stopped: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(arguments: &[&str]) -> Arguments {
        Arguments::try_parse_from([&["hyperx-companion"], arguments].concat()).unwrap()
    }

    #[test]
    fn options_change_the_defaults() {
        let defaults = parse(&[]);
        assert_eq!(defaults.read_interval, 3);
        assert!(defaults.mute_key && !defaults.verbose);

        let changed = parse(&["--read-interval", "10", "--mute-key=false", "-v"]);
        assert_eq!(changed.read_interval, 10);
        assert!(!changed.mute_key && changed.verbose);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn following_can_be_given_with_and_without_a_value() {
        assert!(!parse(&[]).follow_headset);
        assert!(parse(&["--follow-headset"]).follow_headset);
        assert!(!parse(&["--follow-headset", "false"]).follow_headset);
    }
}
