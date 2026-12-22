//! The tray icon and its panel.

mod canvas;
mod controller;
mod icon;
pub mod indicator;
mod look;
mod low_battery;
mod panel;
mod photos;
mod placement;
mod startup;
mod status;
mod symbols;
mod theme;

use std::{
    num::NonZeroU32,
    rc::Rc,
    sync::mpsc::Sender,
    time::{Duration, Instant},
};

use hyperx_companion::headset::{HeadsetState, Update};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalSize},
    event::{ElementState, KeyEvent, MouseButton, MouseScrollDelta, StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoopProxy},
    keyboard::ModifiersState,
    monitor::MonitorHandle,
    window::{CursorIcon, Window, WindowAttributes, WindowId, WindowLevel},
};

use canvas::{Canvas, Fonts};
use controller::{Action, Controller};
use indicator::Indicator;
use look::Look;
use low_battery::LowBattery;
use placement::Area;
use status::HeadsetStatus;
use theme::{Surface, Theme};

/// A click on the tray icon takes the focus, which closes the panel. This soon after, the click
/// must not open it again.
const REOPEN_DELAY: Duration = Duration::from_millis(250);

pub enum UserEvent {
    /// `None` without a headset.
    Device(Option<HeadsetState>),
    TrayPressed,
    TrayReleased,
    Open,
    ToggleStartup,
    Quit,
}

struct Panel {
    window: Rc<Window>,
    surface: softbuffer::Surface<Rc<Window>, Rc<Window>>,
    theme: Theme,
    /// Some window managers report a lost focus before ever giving it.
    had_focus: bool,
}

pub struct PanelApp {
    sender: Sender<Update>,
    proxy: EventLoopProxy<UserEvent>,
    fonts: Fonts,
    controller: Controller,
    options: Option<indicator::Options>,
    indicator: Option<Indicator>,
    /// `None` if the user turned the warning off.
    low_battery: Option<LowBattery>,
    panel: Option<Panel>,
    closed_at: Option<Instant>,
    start_at_login: bool,
    /// The panel was open when the mouse button went down on the icon.
    click_closes_panel: bool,
    modifiers: ModifiersState,
}

impl PanelApp {
    pub fn new(
        sender: Sender<Update>,
        proxy: EventLoopProxy<UserEvent>,
        options: indicator::Options,
        warn_low_battery: bool,
    ) -> Self {
        Self {
            sender,
            proxy,
            fonts: Fonts::load(),
            controller: Controller::default(),
            options: Some(options),
            indicator: None,
            low_battery: warn_low_battery.then(LowBattery::default),
            panel: None,
            closed_at: None,
            start_at_login: false,
            click_closes_panel: false,
            modifiers: ModifiersState::empty(),
        }
    }

    fn update_indicator(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(indicator) = &mut self.indicator {
            let scale = event_loop
                .primary_monitor()
                .map_or(1.0, |monitor| monitor.scale_factor());
            let status = HeadsetStatus::of(self.controller.reported());
            indicator.show(status, scale);
            let warn = |battery: &mut LowBattery| battery.check(status);
            if self.low_battery.as_mut().is_some_and(warn) {
                indicator.notify("Headset battery low", &format!("{} left", status.percent()));
            }
        }
    }

    fn open_panel(&mut self, event_loop: &ActiveEventLoop) {
        if self.panel.is_none() {
            match Panel::new(event_loop) {
                Ok(panel) => self.panel = Some(panel),
                Err(error) => {
                    eprintln!("Could not open the panel: {error}");
                    return;
                }
            }
        }
        self.start_at_login = startup::is_enabled();
        self.controller.reset_input();
        // Twice, since the first time can move it to a monitor with another scale.
        self.draw_panel();
        self.draw_panel();
        if let Some(panel) = &self.panel {
            panel.window.set_visible(true);
            panel.window.focus_window();
        }
    }

    /// Closes it, since Wayland can't hide windows.
    fn close_panel(&mut self) {
        if self.panel.take().is_some() {
            self.controller.reset_input();
            self.closed_at = Some(Instant::now());
        }
    }

    fn draw_panel(&mut self) {
        let Some(panel) = &mut self.panel else {
            return;
        };
        let scale = panel.window.scale_factor() as f32;
        let canvas = self
            .controller
            .draw(&self.fonts, &panel.theme, scale, self.start_at_login);
        panel
            .window
            .set_cursor(if self.controller.hovers_control() {
                CursorIcon::Pointer
            } else {
                CursorIcon::Default
            });
        let tray = self.indicator.as_ref().and_then(Indicator::area);
        if let Err(error) = panel.show(&canvas, tray) {
            eprintln!("Could not draw the panel: {error}");
        }
    }

    fn toggle_startup(&mut self) {
        if let Err(error) = startup::set_enabled(!startup::is_enabled()) {
            eprintln!("Could not change auto-start: {error}");
        }
        self.start_at_login = startup::is_enabled();
        if let Some(indicator) = &mut self.indicator {
            indicator.set_startup(self.start_at_login);
        }
        self.draw_panel();
    }

    fn perform(&mut self, action: Action, event_loop: &ActiveEventLoop) {
        match action {
            Action::None => (),
            Action::Redraw => self.draw_panel(),
            Action::Change(event) => {
                let _ = self.sender.send(event);
                self.draw_panel();
            }
            Action::ToggleStartup => self.toggle_startup(),
            Action::Hide => self.close_panel(),
            Action::Quit => event_loop.exit(),
        }
    }
}

impl Panel {
    fn new(event_loop: &ActiveEventLoop) -> Result<Self, String> {
        let attributes = Window::default_attributes()
            .with_title("HyperXCompanion")
            .with_inner_size(LogicalSize::new(300.0, 300.0))
            .with_transparent(panel::corner_radius(Look::current()) > 0.0)
            .with_visible(false)
            .with_decorations(false)
            .with_resizable(false)
            .with_window_level(WindowLevel::AlwaysOnTop);
        let window = event_loop
            .create_window(with_system_style(attributes))
            .map_err(|error| error.to_string())?;
        let window = Rc::new(window);
        let surface = softbuffer::Context::new(Rc::clone(&window))
            .and_then(|context| softbuffer::Surface::new(&context, Rc::clone(&window)))
            .map_err(|error| error.to_string())?;
        #[cfg(target_os = "macos")]
        round_corners(&window);
        Ok(Self {
            window,
            surface,
            theme: Theme::current(Surface::App),
            had_focus: false,
        })
    }

    fn show(&mut self, canvas: &Canvas, tray: Option<Area>) -> Result<(), String> {
        let size = PhysicalSize::new(canvas.pixmap.width(), canvas.pixmap.height());
        if self.window.inner_size() != size {
            let _ = self.window.request_inner_size(size);
        }
        #[cfg(target_os = "linux")]
        let tray = tray.or_else(|| self.usual_tray());
        if let Some((tray, (monitor, scale))) = tray.zip(self.monitor_of(tray)) {
            self.window
                .set_outer_position(placement::near_tray(size, tray, monitor, scale));
        }

        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return Ok(());
        };
        self.surface
            .resize(width, height)
            .map_err(|error| error.to_string())?;
        let mut buffer = self
            .surface
            .buffer_mut()
            .map_err(|error| error.to_string())?;
        // The alpha byte only matters on X11, for the corners.
        for (target, source) in buffer.iter_mut().zip(canvas.pixmap.pixels()) {
            *target =
                u32::from_be_bytes([source.alpha(), source.red(), source.green(), source.blue()]);
        }
        buffer.present().map_err(|error| error.to_string())
    }

    #[cfg(target_os = "linux")]
    fn usual_tray(&self) -> Option<Area> {
        let monitor = self
            .window
            .primary_monitor()
            .or_else(|| self.window.current_monitor())?;
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        Some(placement::usual_tray(
            area_of(&monitor),
            monitor.scale_factor(),
            &desktop,
        ))
    }

    /// Of the monitor with the tray icon.
    fn monitor_of(&self, tray: Option<Area>) -> Option<(Area, f64)> {
        let (x, y) = tray?.center();
        self.window
            .available_monitors()
            .find(|monitor| area_of(monitor).contains(x, y))
            .or_else(|| self.window.current_monitor())
            .map(|monitor| (area_of(&monitor), monitor.scale_factor()))
    }
}

fn area_of(monitor: &MonitorHandle) -> Area {
    Area {
        x: monitor.position().x as f64,
        y: monitor.position().y as f64,
        width: monitor.size().width as f64,
        height: monitor.size().height as f64,
    }
}

#[cfg(target_os = "windows")]
fn with_system_style(attributes: WindowAttributes) -> WindowAttributes {
    use winit::platform::windows::{CornerPreference, WindowAttributesExtWindows};
    attributes
        .with_skip_taskbar(true)
        .with_undecorated_shadow(true)
        .with_corner_preference(CornerPreference::Round)
}

#[cfg(target_os = "linux")]
fn with_system_style(attributes: WindowAttributes) -> WindowAttributes {
    use winit::platform::{wayland, x11};
    const APP_ID: &str = "hyperx-companion";
    let attributes = x11::WindowAttributesExtX11::with_x11_window_type(
        attributes,
        vec![x11::WindowType::Utility],
    );
    let attributes = x11::WindowAttributesExtX11::with_name(attributes, APP_ID, APP_ID);
    wayland::WindowAttributesExtWayland::with_name(attributes, APP_ID, APP_ID)
}

#[cfg(target_os = "macos")]
fn with_system_style(attributes: WindowAttributes) -> WindowAttributes {
    use winit::platform::macos::WindowAttributesExtMacOS;
    attributes.with_has_shadow(true)
}

#[cfg(target_os = "macos")]
fn round_corners(window: &Window) {
    use objc2::{msg_send, runtime::AnyObject};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = window.window_handle() else {
        return;
    };
    if let RawWindowHandle::AppKit(handle) = handle.as_raw() {
        let radius = panel::corner_radius(Look::Mac) as f64;
        // SAFETY: the handle holds a valid NSView while the window exists, and the surface
        // already gave the view a layer.
        unsafe {
            let view: &AnyObject = handle.ns_view.cast().as_ref();
            let layer: *mut AnyObject = msg_send![view, layer];
            if let Some(layer) = layer.as_ref() {
                let _: () = msg_send![layer, setCornerRadius: radius];
                let _: () = msg_send![layer, setMasksToBounds: true];
            }
        }
    }
}

impl ApplicationHandler<UserEvent> for PanelApp {
    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
        if cause != StartCause::Init {
            return;
        }
        startup::initialize();
        let Some(options) = self.options.take() else {
            return;
        };
        match Indicator::new(self.proxy.clone(), options) {
            Ok(indicator) => {
                self.indicator = Some(indicator);
                self.update_indicator(event_loop);
            }
            Err(error) => {
                eprintln!("Could not create the tray icon: {error}");
                event_loop.exit();
            }
        }
    }

    fn resumed(&mut self, _event_loop: &ActiveEventLoop) {}

    fn user_event(&mut self, event_loop: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Device(state) => {
                self.controller.set_device(state);
                self.update_indicator(event_loop);
                self.draw_panel();
            }
            UserEvent::TrayPressed => {
                self.click_closes_panel = self.panel.is_some()
                    || self
                        .closed_at
                        .is_some_and(|time| time.elapsed() < REOPEN_DELAY);
            }
            UserEvent::TrayReleased if std::mem::take(&mut self.click_closes_panel) => {
                self.close_panel()
            }
            UserEvent::TrayReleased | UserEvent::Open => self.open_panel(event_loop),
            UserEvent::ToggleStartup => self.toggle_startup(),
            UserEvent::Quit => event_loop.exit(),
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        // A closed panel can still get events.
        let Some(panel) = self.panel.as_mut().filter(|panel| panel.window.id() == id) else {
            return;
        };
        let action = match event {
            WindowEvent::Focused(true) => {
                panel.had_focus = true;
                Action::None
            }
            WindowEvent::Focused(false) if panel.had_focus => Action::Hide,
            WindowEvent::CloseRequested => Action::Hide,
            WindowEvent::ThemeChanged(_) => {
                panel.theme = Theme::current(Surface::App);
                Action::Redraw
            }
            WindowEvent::RedrawRequested => {
                // X11 only focuses windows that are already on screen.
                if !panel.had_focus {
                    panel.window.focus_window();
                }
                Action::Redraw
            }
            WindowEvent::ScaleFactorChanged { .. } => Action::Redraw,
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
                Action::None
            }
            WindowEvent::CursorMoved { position, .. } => {
                let position = position.to_logical::<f32>(panel.window.scale_factor());
                self.controller.move_pointer(position.x, position.y)
            }
            WindowEvent::CursorLeft { .. } => self.controller.pointer_left(),
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => self.controller.press_mouse(),
                ElementState::Released => self.controller.release_mouse(),
            },
            WindowEvent::MouseWheel {
                delta: MouseScrollDelta::LineDelta(_, lines),
                ..
            } => self.controller.scroll(lines),
            WindowEvent::KeyboardInput {
                event:
                    KeyEvent {
                        logical_key,
                        state: ElementState::Pressed,
                        ..
                    },
                ..
            } => self.controller.press_key(&logical_key, self.modifiers),
            _ => Action::None,
        };
        self.perform(action, event_loop);
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        // Or the icon stays in the taskbar.
        self.indicator = None;
        self.panel = None;
    }
}

#[cfg(test)]
fn test_headset() -> HeadsetState {
    use hyperx_companion::headset::{Abilities, Power};
    let name = Some("HyperX Cloud Alpha Wireless".to_string());
    HeadsetState {
        online: Some(true),
        battery: Some(78),
        power: Some(Power::OnBattery),
        side_tone: Some(true),
        side_tone_level: Some(125),
        voice_prompts: Some(true),
        idle_off: Some(Duration::from_secs(20 * 60)),
        can: Abilities {
            side_tone: true,
            side_tone_level: true,
            mic_mute: true,
            voice_prompts: true,
            idle_off: true,
            ..Abilities::default()
        },
        ..HeadsetState::new(0x03F0, 0x098D, name)
    }
}
