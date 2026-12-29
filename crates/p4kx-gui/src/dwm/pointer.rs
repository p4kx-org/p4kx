// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Mouse detection on touch-capable Windows desktops.

use std::time::{Duration, Instant};

use egui::{Context, Id};
use flieder_egui::design::Capabilities;
use windows_sys::Win32::UI::Input::{GetRawInputDeviceList, RAWINPUTDEVICELIST, RIM_TYPEMOUSE};

const REFRESH: Duration = Duration::from_secs(1);

/// Windows can report a mouse port even when the last mouse has been removed.
pub(super) fn touch_capabilities(ctx: &Context) -> Capabilities {
    let key = Id::unique("touch-pointer-devices");
    if let Some((updated, devices)) = ctx.data(|data| data.get_temp::<(Instant, Capabilities)>(key))
        && updated.elapsed() < REFRESH
    {
        return devices;
    }
    let devices = enumerate().map_or(Capabilities::Touch, |list| classify(&list));
    ctx.data_mut(|data| data.insert_temp(key, (Instant::now(), devices)));
    devices
}

fn classify(devices: &[RAWINPUTDEVICELIST]) -> Capabilities {
    if devices
        .iter()
        .any(|entry| entry.dwType == RIM_TYPEMOUSE && !entry.hDevice.is_null())
    {
        Capabilities::Hybrid
    } else {
        Capabilities::Touch
    }
}

/// Reads the attached devices. A change during enumeration can invalidate the buffer size.
///
/// # Safety
/// The first call queries the count. The second receives that many writable, aligned entries.
#[expect(
    clippy::undocumented_unsafe_blocks,
    reason = "documented in the Safety section"
)]
fn enumerate() -> Option<Vec<RAWINPUTDEVICELIST>> {
    let size = u32::try_from(size_of::<RAWINPUTDEVICELIST>()).ok()?;
    let mut count = 0;
    if unsafe { GetRawInputDeviceList(std::ptr::null_mut(), &raw mut count, size) } != 0
        || count == 0
    {
        return None;
    }
    let mut devices = vec![RAWINPUTDEVICELIST::default(); usize::try_from(count).ok()?];
    let written = unsafe { GetRawInputDeviceList(devices.as_mut_ptr(), &raw mut count, size) };
    if written == u32::MAX {
        return None;
    }
    devices.truncate(usize::try_from(written).ok()?);
    Some(devices)
}

#[cfg(test)]
mod tests {
    use flieder_egui::design::{Density, DensityPreference};
    use windows_sys::Win32::UI::Input::{RAWINPUTDEVICELIST, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE};

    #[test]
    fn undocking_restores_touch_targets_without_forgetting_compact() {
        let mouse = RAWINPUTDEVICELIST {
            dwType: RIM_TYPEMOUSE,
            hDevice: std::ptr::dangling_mut(),
        };
        let keyboard = RAWINPUTDEVICELIST {
            dwType: RIM_TYPEKEYBOARD,
            ..mouse
        };
        let size = |devices: &[RAWINPUTDEVICELIST]| {
            DensityPreference::Compact.resolve(super::classify(devices), Density::Comfortable)
        };
        assert_eq!(size(&[mouse, keyboard]), Density::Compact);
        assert_eq!(
            size(&[RAWINPUTDEVICELIST::default(), keyboard]),
            Density::Touch
        );
        assert_eq!(size(&[]), Density::Touch);
        assert_eq!(size(&[mouse]), Density::Compact);
    }
}
