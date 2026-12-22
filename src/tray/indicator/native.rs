//! Tray icon on Windows and macOS.

use tray_icon::{
    menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem},
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};
use winit::event_loop::EventLoopProxy;

use super::{icon_pixels, Appearance, Options, GRID_PIXELS};
use crate::tray::status::HeadsetStatus;
use crate::tray::{
    icon,
    look::Look,
    placement::Area,
    startup,
    theme::{Surface, Theme},
    UserEvent,
};

const OPEN: &str = "open";
const STARTUP: &str = "startup";
const QUIT: &str = "quit";

pub struct Indicator {
    icon: TrayIcon,
    startup_item: CheckMenuItem,
    options: Options,
    shown: Option<Appearance>,
}

fn menu_event(id: &MenuId) -> Option<UserEvent> {
    match id.as_ref() {
        OPEN => Some(UserEvent::Open),
        STARTUP => Some(UserEvent::ToggleStartup),
        QUIT => Some(UserEvent::Quit),
        _ => None,
    }
}

fn click_event(event: &TrayIconEvent) -> Option<UserEvent> {
    match event {
        TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state,
            ..
        } => Some(match button_state {
            MouseButtonState::Down => UserEvent::TrayPressed,
            MouseButtonState::Up => UserEvent::TrayReleased,
        }),
        _ => None,
    }
}

impl Indicator {
    pub fn new(proxy: EventLoopProxy<UserEvent>, options: Options) -> Result<Self, String> {
        #[cfg(target_os = "windows")]
        // SAFETY: called on the main thread before the menu exists.
        unsafe {
            match_menu_to_theme()
        };
        let menu_proxy = proxy.clone();
        MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
            if let Some(event) = menu_event(&event.id) {
                let _ = menu_proxy.send_event(event);
            }
        }));
        TrayIconEvent::set_event_handler(Some(move |event| {
            if let Some(event) = click_event(&event) {
                let _ = proxy.send_event(event);
            }
        }));

        let startup_item = CheckMenuItem::with_id(
            STARTUP,
            Look::current().startup_label(),
            true,
            startup::is_enabled(),
            None,
        );
        let menu = Menu::with_items(&[
            &MenuItem::with_id(OPEN, "Open", true, None),
            &startup_item,
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id(QUIT, "Quit", true, None),
        ])
        .map_err(|error| error.to_string())?;
        // Without a first picture the icon can stay blank while the taskbar loads.
        let first = HeadsetStatus::Missing;
        let picture = render(
            first,
            &taskbar_theme(&options),
            icon_pixels(GRID_PIXELS, 1.0),
        )?;
        let icon = TrayIconBuilder::new()
            .with_icon(picture)
            .with_icon_as_template(TEMPLATE)
            .with_tooltip(first.tooltip())
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .map_err(|error| error.to_string())?;
        #[cfg(target_os = "windows")]
        super::pin::pin_by_default();
        Ok(Self {
            icon,
            startup_item,
            options,
            shown: None,
        })
    }

    pub fn show(&mut self, state: HeadsetStatus, scale: f64) {
        let theme = taskbar_theme(&self.options);
        let wanted = Appearance {
            state,
            theme,
            pixels: icon_pixels(GRID_PIXELS, scale),
        };
        if self.shown == Some(wanted) {
            return;
        }
        let symbol = if TEMPLATE {
            self.icon.set_title(Some(state.percent()));
            state.without_level()
        } else {
            state
        };
        let result = render(symbol, &theme, wanted.pixels).and_then(|picture| {
            // Template only matters on macOS.
            if TEMPLATE {
                self.icon.set_icon_with_as_template(Some(picture), true)
            } else {
                self.icon.set_icon(Some(picture))
            }
            .map_err(|error| error.to_string())
        });
        let tooltip = self.icon.set_tooltip(Some(state.tooltip()));
        // If this fails, the next state tries again.
        self.shown = match (result, tooltip) {
            (Ok(()), Ok(())) => Some(wanted),
            (Err(error), _) => {
                eprintln!("Could not update the tray icon: {error}");
                None
            }
            (_, Err(error)) => {
                eprintln!("Could not update the tray tooltip: {error}");
                None
            }
        };
    }

    #[cfg(target_os = "windows")]
    pub fn notify(&self, title: &str, text: &str) {
        use windows::Win32::{
            Foundation::HWND,
            UI::Shell::{Shell_NotifyIconW, NIF_INFO, NIIF_WARNING, NIM_MODIFY, NOTIFYICONDATAW},
        };
        /// `tray_icon` keeps the number of its icon to itself, but it counts up from 1.
        const ICON_IDS: std::ops::RangeInclusive<u32> = 1..=8;

        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: HWND(self.icon.window_handle()),
            uFlags: NIF_INFO,
            dwInfoFlags: NIIF_WARNING,
            ..Default::default()
        };
        copy_text(title, &mut data.szInfoTitle);
        copy_text(text, &mut data.szInfo);
        let shown = ICON_IDS.into_iter().any(|id| {
            data.uID = id;
            // SAFETY: the window belongs to the icon, which exists as long as `self`.
            unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) }.as_bool()
        });
        if !shown {
            eprintln!("Could not show the notification \"{title}\"");
        }
    }

    /// Goes through `osascript`, since macOS only accepts notifications from app bundles.
    #[cfg(target_os = "macos")]
    pub fn notify(&self, title: &str, text: &str) {
        const SCRIPT: &str = "on run {title, message}
            display notification message with title title
        end run";
        let result = std::process::Command::new("osascript")
            .args(["-e", SCRIPT, title, text])
            .status();
        if let Err(error) = result {
            eprintln!("Could not show the notification \"{title}\": {error}");
        }
    }

    pub fn set_startup(&mut self, enabled: bool) {
        self.startup_item.set_checked(enabled);
    }

    pub fn area(&self) -> Option<Area> {
        self.icon.rect().map(|rect| Area {
            x: rect.position.x,
            y: rect.position.y,
            width: rect.size.width as f64,
            height: rect.size.height as f64,
        })
    }
}

/// Leaves room for the zero at the end.
#[cfg(target_os = "windows")]
fn copy_text(text: &str, target: &mut [u16]) {
    let room = target.len() - 1;
    for (target, unit) in target[..room].iter_mut().zip(text.encode_utf16()) {
        *target = unit;
    }
}

/// macOS colors the icon itself.
const TEMPLATE: bool = cfg!(target_os = "macos");

fn taskbar_theme(options: &Options) -> Theme {
    let theme = Theme::current(Surface::Taskbar);
    if TEMPLATE || options.monochrome {
        theme.monochrome()
    } else {
        theme
    }
}

fn render(state: HeadsetStatus, theme: &Theme, pixels: u32) -> Result<tray_icon::Icon, String> {
    let drawing = icon::draw_tray_icon(state, theme, pixels);
    tray_icon::Icon::from_rgba(icon::to_rgba(&drawing), pixels, pixels)
        .map_err(|error| error.to_string())
}

/// Makes the tray menu follow the Windows theme. These uxtheme functions are undocumented.
#[cfg(target_os = "windows")]
unsafe fn match_menu_to_theme() {
    use windows::core::{w, PCSTR};
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

    const SET_PREFERRED_APP_MODE: usize = 135;
    const FLUSH_MENU_THEMES: usize = 136;
    const ALLOW_DARK: i32 = 1;

    let Ok(uxtheme) = LoadLibraryW(w!("uxtheme.dll")) else {
        return;
    };
    if let Some(function) = GetProcAddress(uxtheme, PCSTR(SET_PREFERRED_APP_MODE as *const u8)) {
        let set_preferred_app_mode: unsafe extern "system" fn(i32) -> i32 =
            std::mem::transmute(function);
        set_preferred_app_mode(ALLOW_DARK);
    }
    if let Some(function) = GetProcAddress(uxtheme, PCSTR(FLUSH_MENU_THEMES as *const u8)) {
        let flush_menu_themes: unsafe extern "system" fn() = std::mem::transmute(function);
        flush_menu_themes();
    }
}
