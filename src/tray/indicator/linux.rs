//! Linux tray icon, using StatusNotifierItem.

use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use dbus::{arg::PropMap, blocking::Connection};
use ksni::{
    blocking::{Handle, TrayMethods},
    menu::{CheckmarkItem, StandardItem},
    Category, Icon, MenuItem, OfflineReason, ToolTip, Tray,
};
use winit::event_loop::EventLoopProxy;

use super::{Appearance, Options};
use crate::tray::{
    icon,
    look::Look,
    placement::Area,
    startup,
    status::HeadsetStatus,
    theme::{Surface, Theme},
    UserEvent,
};

/// The desktop picks one.
const ICON_SIZES: [u32; 5] = [16, 22, 24, 32, 48];
/// Assumed icon size. Desktops only tell where it was clicked.
const ICON_AREA: f64 = 32.0;

pub struct Indicator {
    handle: Handle<Item>,
    clicked_at: Arc<Mutex<Option<(i32, i32)>>>,
    monochrome: bool,
    shown: Option<Appearance>,
}

struct Item {
    send: Box<dyn Fn(UserEvent) + Send>,
    clicked_at: Arc<Mutex<Option<(i32, i32)>>>,
    icons: Vec<Icon>,
    tooltip: String,
    start_at_login: bool,
    follow_headset: Arc<AtomicBool>,
}

impl Indicator {
    pub fn new(proxy: EventLoopProxy<UserEvent>, options: Options) -> Result<Self, String> {
        let clicked_at = Arc::new(Mutex::new(None));
        let item = Item {
            send: Box::new(move |event| {
                let _ = proxy.send_event(event);
            }),
            clicked_at: Arc::clone(&clicked_at),
            icons: Vec::new(),
            tooltip: String::new(),
            start_at_login: startup::is_enabled(),
            follow_headset: options.follow_headset,
        };
        // At login the tray may not be there yet.
        let handle = item
            .assume_sni_available(true)
            .spawn()
            .map_err(|error| error.to_string())?;
        Ok(Self {
            handle,
            clicked_at,
            monochrome: options.monochrome,
            shown: None,
        })
    }

    pub fn show(&mut self, state: HeadsetStatus, _scale: f64) {
        let mut theme = Theme::current(Surface::Taskbar);
        if self.monochrome {
            theme = theme.monochrome();
        }
        let wanted = Appearance {
            state,
            theme,
            pixels: 0,
        };
        if self.shown == Some(wanted) {
            return;
        }
        self.handle.update(|item| {
            item.icons = ICON_SIZES.map(|size| argb_icon(state, &theme, size)).into();
            item.tooltip = state.tooltip();
        });
        self.shown = Some(wanted);
    }

    pub fn notify(&self, title: &str, text: &str) {
        if let Err(error) = send_notification(title, text) {
            eprintln!("Could not show the notification \"{title}\": {error}");
        }
    }

    pub fn set_startup(&mut self, enabled: bool) {
        self.handle.update(|item| item.start_at_login = enabled);
    }

    /// Where it was clicked, if the desktop tells.
    pub fn area(&self) -> Option<Area> {
        let (x, y) = (*self.clicked_at.lock().ok()?)?;
        Some(Area {
            x: x as f64 - ICON_AREA / 2.0,
            y: y as f64 - ICON_AREA / 2.0,
            width: ICON_AREA,
            height: ICON_AREA,
        })
    }
}

fn send_notification(title: &str, text: &str) -> Result<(), dbus::Error> {
    const TIMEOUT: Duration = Duration::from_millis(500);
    /// Lets the desktop decide how long to show it.
    const DEFAULT_TIME: i32 = -1;
    let connection = Connection::new_session()?;
    let desktop = connection.with_proxy(
        "org.freedesktop.Notifications",
        "/org/freedesktop/Notifications",
        TIMEOUT,
    );
    let actions: Vec<&str> = Vec::new();
    let hints = PropMap::new();
    let replaces = 0u32;
    let (_id,): (u32,) = desktop.method_call(
        "org.freedesktop.Notifications",
        "Notify",
        (
            "HyperXCompanion",
            replaces,
            "battery-low",
            title,
            text,
            actions,
            hints,
            DEFAULT_TIME,
        ),
    )?;
    Ok(())
}

fn argb_icon(state: HeadsetStatus, theme: &Theme, size: u32) -> Icon {
    let mut data = icon::to_rgba(&icon::draw_tray_icon(state, theme, size));
    for pixel in data.as_chunks_mut::<4>().0 {
        pixel.rotate_right(1);
    }
    Icon {
        width: size as i32,
        height: size as i32,
        data,
    }
}

impl Tray for Item {
    fn id(&self) -> String {
        "hyperx-companion".into()
    }

    fn title(&self) -> String {
        "HyperXCompanion".into()
    }

    fn category(&self) -> Category {
        Category::Hardware
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        self.icons.clone()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: self.tooltip.clone(),
            ..Default::default()
        }
    }

    fn activate(&mut self, x: i32, y: i32) {
        if let Ok(mut clicked_at) = self.clicked_at.lock() {
            // Some desktops only send zeros.
            *clicked_at = Some((x, y)).filter(|position| *position != (0, 0));
        }
        (self.send)(UserEvent::TrayPressed);
        (self.send)(UserEvent::TrayReleased);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let item = |label: &str, event: fn() -> UserEvent| {
            StandardItem {
                label: label.into(),
                activate: Box::new(move |this: &mut Self| (this.send)(event())),
                ..Default::default()
            }
            .into()
        };
        vec![
            item("Open", || UserEvent::Open),
            CheckmarkItem {
                label: Look::current().startup_label().into(),
                checked: self.start_at_login,
                activate: Box::new(|this: &mut Self| (this.send)(UserEvent::ToggleStartup)),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Switch audio output to the headset".into(),
                checked: self.follow_headset.load(Ordering::Relaxed),
                activate: Box::new(|this: &mut Self| {
                    this.follow_headset.fetch_xor(true, Ordering::Relaxed);
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            item("Quit", || UserEvent::Quit),
        ]
    }

    fn watcher_offline(&self, _reason: OfflineReason) -> bool {
        eprintln!("No system tray yet. The icon appears once the desktop has one.");
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn item() -> (Item, mpsc::Receiver<UserEvent>) {
        let (sender, events) = mpsc::channel();
        let item = Item {
            send: Box::new(move |event| sender.send(event).unwrap()),
            clicked_at: Arc::default(),
            icons: Vec::new(),
            tooltip: String::new(),
            start_at_login: false,
            follow_headset: Arc::default(),
        };
        (item, events)
    }

    #[test]
    fn a_click_opens_the_panel_where_the_icon_is() {
        let (mut item, events) = item();
        item.activate(1800, 1060);
        assert!(matches!(events.recv(), Ok(UserEvent::TrayPressed)));
        assert!(matches!(events.recv(), Ok(UserEvent::TrayReleased)));
        assert_eq!(*item.clicked_at.lock().unwrap(), Some((1800, 1060)));
        item.activate(0, 0);
        assert_eq!(*item.clicked_at.lock().unwrap(), None);
    }

    #[test]
    fn menu_offers_the_app_controls() {
        let (mut item, events) = item();
        for entry in item.menu() {
            match entry {
                MenuItem::Standard(entry) => (entry.activate)(&mut item),
                MenuItem::Checkmark(entry) => (entry.activate)(&mut item),
                _ => (),
            }
        }
        let events: Vec<UserEvent> = events.try_iter().collect();
        assert!(matches!(
            events[..],
            [UserEvent::Open, UserEvent::ToggleStartup, UserEvent::Quit]
        ));
        assert!(item.follow_headset.load(Ordering::Relaxed));
    }

    #[test]
    fn icon_bytes_start_with_alpha() {
        let state = HeadsetStatus::On;
        let icon = argb_icon(state, &Theme::dark(), 16);
        assert_eq!(icon.data.len(), 16 * 16 * 4);
        assert_eq!(icon.data[..4], [0, 0, 0, 0], "the corner is transparent");
        assert!(icon
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[0] == 255));
    }
}
