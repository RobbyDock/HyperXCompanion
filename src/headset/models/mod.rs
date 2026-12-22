//! One table per model. The numbers are explained in `docs/PROTOCOL.md`.

mod alpha;
mod alpha_2_and_flight_2;
mod alpha_s;
mod core_and_three;
mod flight;
mod stinger;
mod three_s_and_mix;
mod three_wired_and_air;
mod two;

use super::profile::Profile;

/// HP bought HyperX, so newer headsets have its vendor ID.
pub const HP: u16 = 0x03F0;
pub const HYPERX: u16 = 0x0951;

pub static ALL: [&Profile; 15] = [
    &alpha::ALPHA_WIRELESS,
    &alpha_2_and_flight_2::ALPHA_2_WIRELESS,
    &alpha_2_and_flight_2::FLIGHT_2,
    &alpha_s::ALPHA_S,
    &core_and_three::TWO_CORE_WIRELESS,
    &core_and_three::THREE_WIRELESS,
    &flight::FLIGHT_WIRELESS,
    &stinger::STINGER_CORE_WIRELESS,
    &three_s_and_mix::THREE_S_WIRELESS,
    &three_s_and_mix::STINGER_3_WIRELESS,
    &three_s_and_mix::MIX_2,
    &three_wired_and_air::THREE,
    &three_wired_and_air::ALPHA_AIR,
    &two::TWO_WIRELESS,
    &two::TWO_WIRELESS_DTS,
];

/// A headset behind the Instant Pair receiver.
pub struct Paired {
    pub product: u16,
    pub name: &'static str,
    pub profile: &'static Profile,
}

/// Their IDs also show up when the headset charges on a cable, so [`find`] leaves them out.
pub static PAIRED: [Paired; 2] = [
    Paired {
        product: 0x05BE,
        name: "HyperX Cloud III S Wireless",
        profile: &alpha_2_and_flight_2::THREE_S_PAIRED,
    },
    Paired {
        product: 0x0BC1,
        name: "HyperX Cloud Flight 2",
        profile: &alpha_2_and_flight_2::FLIGHT_2,
    },
];

pub fn paired(product: u16) -> Option<&'static Paired> {
    PAIRED.iter().find(|paired| paired.product == product)
}

pub fn find(vendor: u16, product: u16) -> Option<&'static Profile> {
    ALL.into_iter()
        .find(|profile| profile.covers(vendor, product))
}
