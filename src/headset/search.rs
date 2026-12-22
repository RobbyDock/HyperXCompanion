//! Finds the plugged in headset.

use std::collections::BTreeSet;

use hidapi::{DeviceInfo, HidApi, HidError};

use super::{
    models, port::Port, profile::Profile, receiver, usb::UsbHeadset, Headset, HeadsetError,
    HeadsetState,
};
use crate::trace;

pub struct Candidate {
    pub port: Box<dyn Port>,
    pub profile: &'static Profile,
    pub state: HeadsetState,
}

/// USB first, then Bluetooth on Linux.
pub fn find() -> Result<Box<dyn Headset>, HeadsetError> {
    let on_usb = find_on_usb();
    #[cfg(target_os = "linux")]
    if on_usb.is_err() {
        if let Ok(Some(headset)) = crate::bluetooth::BluetoothDevice::find() {
            return Ok(Box::new(headset));
        }
    }
    Ok(Box::new(on_usb?))
}

fn find_on_usb() -> Result<UsbHeadset, HeadsetError> {
    let api = HidApi::new()?;
    let mut refused = None;
    let candidates = api.device_list().filter_map(|info| {
        candidate(&api, info)
            .map_err(|error| refused = Some(error))
            .ok()?
    });
    if let Some(headset) = pick(candidates, cfg!(target_os = "windows")) {
        return Ok(headset);
    }
    warn_of_unknown(&api);
    Err(refused.map_or(HeadsetError::NotFound, HeadsetError::Usb))
}

fn candidate(api: &HidApi, info: &DeviceInfo) -> Result<Option<Candidate>, HidError> {
    if receiver::is_receiver(info.vendor_id(), info.product_id()) {
        if !receiver::takes_commands((info.usage_page(), info.usage())) {
            return Ok(None);
        }
        return receiver::find_headset(Box::new(info.open_device(api)?));
    }
    profile_for(info)
        .map(|profile| open(api, info, profile))
        .transpose()
}

/// `None` for other devices, and for the other interfaces of a headset.
fn profile_for(info: &DeviceInfo) -> Option<&'static Profile> {
    let usage = (info.usage_page(), info.usage());
    models::find(info.vendor_id(), info.product_id()).filter(|profile| {
        // Not every system knows the usage.
        usage.0 == 0 || profile.usage.is_none_or(|wanted| wanted == usage)
    })
}

fn open(api: &HidApi, info: &DeviceInfo, profile: &'static Profile) -> Result<Candidate, HidError> {
    let (vendor, product) = (info.vendor_id(), info.product_id());
    trace!("Opening {vendor:04X}:{product:04X}");
    let device = info.open_device(api)?;
    let name = device.get_product_string().ok().flatten();
    Ok(Candidate {
        port: Box::new(device),
        profile,
        state: HeadsetState::new(vendor, product, name),
    })
}

/// Takes the first interface that works. Windows lists several that look alike, so it tries
/// them all. Elsewhere only some models are tried, because it upsets the others.
pub fn pick(candidates: impl IntoIterator<Item = Candidate>, test_all: bool) -> Option<UsbHeadset> {
    let headset = candidates.into_iter().find_map(|candidate| {
        let test = test_all || candidate.profile.test;
        let mut headset = UsbHeadset::new(candidate.port, candidate.profile, candidate.state);
        (!test || headset.passes_test()).then_some(headset)
    })?;
    let name = headset.state().name.as_deref();
    eprintln!("Found {}", name.unwrap_or("a headset without a name"));
    Some(headset)
}

fn warn_of_unknown(api: &HidApi) {
    let unknown: BTreeSet<String> = api
        .device_list()
        .filter(|info| {
            let (vendor, product) = (info.vendor_id(), info.product_id());
            models::find(vendor, product).is_none() && !receiver::is_receiver(vendor, product)
        })
        .filter_map(|info| {
            let name = info
                .product_string()
                .filter(|name| name.contains("HyperX"))?;
            let (vendor, product) = (info.vendor_id(), info.product_id());
            Some(format!("{name} ({vendor:04X}:{product:04X})"))
        })
        .collect();
    for device in unknown {
        eprintln!("Not supported: {device}");
    }
}
