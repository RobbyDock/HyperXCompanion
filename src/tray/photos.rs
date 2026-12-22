//! Product photos.

use std::sync::LazyLock;

use hyperx_companion::headset::{
    models::{HP, HYPERX},
    HeadsetState,
};
use tiny_skia::{Color, Pixmap};

use super::theme::rgb;

const RED: u32 = 0xE8384D;
const BLUE: u32 = 0x3D8BE0;
/// For black and gray headsets.
const SLATE: u32 = 0x8C93B8;

struct Photo {
    /// Vendor and product.
    ids: &'static [(u16, u16)],
    /// Color of the light behind it.
    glow: u32,
    /// With the middle of the headset, as a share of the width and height.
    image: LazyLock<Option<(Pixmap, (f32, f32))>>,
}

macro_rules! photo {
    ($file:literal, $glow:expr, $ids:expr) => {
        Photo {
            ids: &$ids,
            glow: $glow,
            image: LazyLock::new(|| {
                let bytes = include_bytes!(concat!("../../assets/headsets/", $file));
                let image = Pixmap::decode_png(bytes).ok()?;
                let middle = middle_of(&image);
                Some((image, middle))
            }),
        }
    };
}

static PHOTOS: [Photo; 16] = [
    photo!("cloud_alpha_2_wireless.png", SLATE, [(HP, 0x08BE)]),
    photo!("cloud_alpha_air.png", RED, [(HP, 0x07D0)]),
    photo!("cloud_alpha_s.png", BLUE, [(HYPERX, 0x16ED), (HP, 0x0C91)]),
    photo!(
        "cloud_alpha_wireless.png",
        RED,
        [
            (HP, 0x098D),
            (HP, 0x1743),
            (HP, 0x1765),
            (HYPERX, 0x1743),
            (HYPERX, 0x1765)
        ]
    ),
    photo!(
        "cloud_flight.png",
        RED,
        [
            (HP, 0x0E90),
            (HYPERX, 0x1749),
            (HYPERX, 0x16C4),
            (HYPERX, 0x1723)
        ]
    ),
    photo!(
        "cloud_flight_2.png",
        SLATE,
        [(HP, 0x0AC1), (HP, 0x0CC1), (HP, 0x0BC1)]
    ),
    photo!(
        "cloud_flight_s.png",
        SLATE,
        [(HYPERX, 0x16EA), (HYPERX, 0x16EB)]
    ),
    photo!(
        "cloud_ii_core_wireless.png",
        RED,
        [(HP, 0x069F), (HP, 0x0995)]
    ),
    photo!(
        "cloud_ii_wireless.png",
        RED,
        [
            (HYPERX, 0x1718),
            (HYPERX, 0x0B92),
            (HP, 0x1718),
            (HP, 0x018B),
            (HP, 0x0696)
        ]
    ),
    photo!(
        "cloud_iii.png",
        RED,
        [(HP, 0x089D), (HP, 0x03CC), (HP, 0x0ACE)]
    ),
    photo!(
        "cloud_iii_s_wireless.png",
        SLATE,
        [(HP, 0x06BE), (HP, 0x02CC), (HP, 0x05BE)]
    ),
    photo!(
        "cloud_iii_wireless.png",
        RED,
        [(HP, 0x05B7), (HP, 0x0C9D), (HP, 0x0FCC)]
    ),
    photo!("cloud_mix_2.png", SLATE, [(HP, 0x0FAE)]),
    photo!("cloud_stinger_2_wireless.png", SLATE, [(HP, 0x0D93)]),
    photo!(
        "cloud_stinger_3_wireless.png",
        SLATE,
        [(HP, 0x01C6), (HP, 0x0DC5), (HP, 0x03C6)]
    ),
    photo!(
        "cloud_stinger_core_wireless.png",
        BLUE,
        [(HYPERX, 0x170B), (HP, 0x170B), (HP, 0x0A8E)]
    ),
];

fn find(device: &HeadsetState) -> Option<&'static Photo> {
    PHOTOS
        .iter()
        .find(|photo| photo.ids.contains(&(device.vendor, device.product)))
}

pub fn of(device: &HeadsetState) -> Option<&'static Pixmap> {
    Some(&find(device)?.image.as_ref()?.0)
}

/// The microphone sticks out on one side, so this is not the middle of the photo.
pub fn middle(device: &HeadsetState) -> Option<(f32, f32)> {
    Some(find(device)?.image.as_ref()?.1)
}

/// The center of mass. The microphone hardly counts.
fn middle_of(image: &Pixmap) -> (f32, f32) {
    let (width, height) = (image.width(), image.height());
    let (mut x, mut y, mut mass) = (0.0, 0.0, 0.0);
    for (index, pixel) in (0..).zip(image.pixels()) {
        let alpha = f64::from(pixel.alpha());
        x += alpha * f64::from(index % width);
        y += alpha * f64::from(index / width);
        mass += alpha;
    }
    if mass == 0.0 {
        return (0.5, 0.5);
    }
    let share = |sum: f64, length: u32| (sum / mass / f64::from(length)) as f32;
    (share(x, width), share(y, height))
}

pub fn glow(device: &HeadsetState) -> Option<Color> {
    find(device).map(|photo| rgb(photo.glow))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_decode() {
        for photo in &PHOTOS {
            assert!(photo.image.is_some(), "{:04X?}", photo.ids);
        }
    }

    #[test]
    fn the_microphone_does_not_count_for_the_middle() {
        let red = HeadsetState::new(HP, 0x098D, None);
        let (x, y) = middle(&red).unwrap();
        assert!((0.55..0.7).contains(&x), "{x}");
        assert!((0.4..0.65).contains(&y), "{y}");
        assert_eq!(middle_of(&Pixmap::new(4, 4).unwrap()), (0.5, 0.5));
    }
}
