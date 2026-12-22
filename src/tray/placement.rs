//! Where the panel opens.

use winit::dpi::{PhysicalPosition, PhysicalSize};

const SCREEN_MARGIN: f64 = 12.0;

/// In pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    pub fn contains(&self, x: f64, y: f64) -> bool {
        (self.x..self.x + self.width).contains(&x) && (self.y..self.y + self.height).contains(&y)
    }

    pub fn center(&self) -> (f64, f64) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
}

/// GNOME and some others don't say where the icon is. Guess the right corner, at the top on
/// GNOME and at the bottom elsewhere.
#[cfg(target_os = "linux")]
pub fn usual_tray(monitor: Area, scale: f64, desktop: &str) -> Area {
    const BAR: f64 = 32.0;
    let bar = BAR * scale;
    let top = desktop.contains("GNOME");
    Area {
        x: monitor.x + monitor.width - bar,
        y: monitor.y + if top { 0.0 } else { monitor.height - bar },
        width: bar,
        height: bar,
    }
}

/// Centered on the icon, but inside the monitor.
pub fn near_tray(
    size: PhysicalSize<u32>,
    tray: Area,
    monitor: Area,
    scale: f64,
) -> PhysicalPosition<i32> {
    let margin = SCREEN_MARGIN * scale;
    let (width, height) = (size.width as f64, size.height as f64);
    let (center, middle) = tray.center();
    let y = if middle > monitor.center().1 {
        tray.y - margin - height
    } else {
        tray.y + tray.height + margin
    };
    let x = (center - width / 2.0)
        .min(monitor.x + monitor.width - margin - width)
        .max(monitor.x + margin);
    let y = y
        .min(monitor.y + monitor.height - margin - height)
        .max(monitor.y + margin);
    PhysicalPosition::new(x.round() as i32, y.round() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: PhysicalSize<u32> = PhysicalSize::new(340, 400);
    const MONITOR: Area = area(0.0, 0.0, 1920.0, 1080.0);

    const fn area(x: f64, y: f64, width: f64, height: f64) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn opens_above_a_taskbar_at_the_bottom() {
        let tray = area(1000.0, 1040.0, 20.0, 40.0);
        let position = near_tray(SIZE, tray, MONITOR, 1.0);
        assert_eq!(position, PhysicalPosition::new(840, 628));
    }

    #[test]
    fn opens_below_a_menu_bar_at_the_top() {
        let tray = area(1000.0, 0.0, 20.0, 24.0);
        let position = near_tray(SIZE, tray, MONITOR, 1.0);
        assert_eq!(position, PhysicalPosition::new(840, 36));
    }

    #[test]
    fn stays_on_the_monitor_of_the_icon() {
        let left = area(-1920.0, 0.0, 1920.0, 1080.0);
        let tray = area(-20.0, 1040.0, 20.0, 40.0);
        assert!(left.contains(tray.x, tray.y) && !MONITOR.contains(tray.x, tray.y));
        let position = near_tray(SIZE, tray, left, 2.0);
        assert_eq!(position, PhysicalPosition::new(-364, 616));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn opens_in_the_corner_of_the_bar_if_the_icon_is_not_known() {
        let gnome = usual_tray(MONITOR, 1.0, "ubuntu:GNOME");
        let position = near_tray(SIZE, gnome, MONITOR, 1.0);
        assert_eq!(position, PhysicalPosition::new(1568, 44));
        let other = usual_tray(MONITOR, 1.0, "KDE");
        let position = near_tray(SIZE, other, MONITOR, 1.0);
        assert_eq!(position, PhysicalPosition::new(1568, 636));
    }
}
