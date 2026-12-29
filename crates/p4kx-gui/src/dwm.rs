// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The tint of the native Windows frame through the Desktop Window Manager.

#![expect(
    unsafe_code,
    reason = "native desktop settings and frame colours use Win32"
)]

use std::ffi::c_void;

use egui::Color32;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
};

use flieder_egui::design::{Capabilities, Rgb};
use windows_sys::Win32::Graphics::Gdi::{
    COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_HOTLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT,
    GetSysColor, SYS_COLOR_INDEX,
};
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_MAXIMUMTOUCHES, SM_MOUSEPRESENT, SPI_GETCLIENTAREAANIMATION,
    SPI_GETHIGHCONTRAST, SystemParametersInfoW,
};

use crate::theme::{ForcedColours, Platform, ink};

/// Reads desktop preferences independently of the stored profile.
pub(crate) fn platform() -> Platform {
    Platform {
        capabilities: Some(capabilities()),
        reduced: motion_disabled(),
        colours: forced().then(|| ForcedColours {
            window: system_colour(COLOR_WINDOW),
            text: system_colour(COLOR_WINDOWTEXT),
            link: system_colour(COLOR_HOTLIGHT),
            highlight: system_colour(COLOR_HIGHLIGHT),
            selected: system_colour(COLOR_HIGHLIGHTTEXT),
        }),
    }
}

/// Reads the simultaneous pointing capabilities.
///
/// # Safety
/// Each metric is a fixed index without pointer arguments.
#[expect(
    clippy::undocumented_unsafe_blocks,
    reason = "documented in the Safety section"
)]
fn capabilities() -> Capabilities {
    let touch = unsafe { GetSystemMetrics(SM_MAXIMUMTOUCHES) > 0 };
    let mouse = unsafe { GetSystemMetrics(SM_MOUSEPRESENT) != 0 };
    match (touch, mouse) {
        (true, true) => Capabilities::Hybrid,
        (true, false) => Capabilities::Touch,
        (false, true) => Capabilities::Precise,
        (false, false) => Capabilities::Unknown,
    }
}

/// Reads the client animation flag.
///
/// # Safety
/// This read-only action writes one Win32 BOOL into the local signed integer.
#[expect(
    clippy::undocumented_unsafe_blocks,
    reason = "documented in the Safety section"
)]
fn motion_disabled() -> bool {
    let mut enabled = 1_i32;
    let read = unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0)
    };
    read != 0 && enabled == 0
}

/// Reads the desktop colour override flag.
///
/// # Safety
/// Both sizes match the writable local structure. No returned scheme pointer is dereferenced.
#[expect(
    clippy::undocumented_unsafe_blocks,
    reason = "documented in the Safety section"
)]
fn forced() -> bool {
    let Ok(size) = u32::try_from(size_of::<HIGHCONTRASTW>()) else {
        return false;
    };
    let mut settings = HIGHCONTRASTW {
        cbSize: size,
        ..Default::default()
    };
    let read =
        unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, size, (&raw mut settings).cast(), 0) };
    read != 0 && settings.dwFlags & HCF_HIGHCONTRASTON != 0
}

/// Reads the RGB components of a system colour.
///
/// # Safety
/// `GetSysColor` accepts a scalar index and returns the colour by value.
#[expect(
    clippy::undocumented_unsafe_blocks,
    reason = "documented in the Safety section"
)]
fn system_colour(index: SYS_COLOR_INDEX) -> Rgb {
    let [red, green, blue, _] = unsafe { GetSysColor(index) }.to_le_bytes();
    Rgb::new(red, green, blue)
}

/// Tints the frame of `window` in the P4KX colours.
///
/// The frame keeps snap layouts, shadow and rounded corners. A window without a Win32 handle,
/// or a Windows version without one of the attributes, keeps the default for it.
pub fn tint(window: &impl HasWindowHandle) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return;
    };
    let hwnd = win32.hwnd.get() as HWND;
    set(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        u32::from(ink::palette().mode.is_dark()),
    );
    let (caption, text) = ink::caption();
    set(hwnd, DWMWA_CAPTION_COLOR, colorref(caption));
    set(hwnd, DWMWA_TEXT_COLOR, colorref(text));
    set(hwnd, DWMWA_BORDER_COLOR, colorref(ink::rule()));
}

/// Sets the 32-bit DWM `attribute` of `hwnd` to `value`, ignoring a refusal.
///
/// # Safety
///
/// The call reads exactly the four bytes of the local `value`, whose address and size it passes.
/// `hwnd` comes from a borrowed window handle that is valid while [`tint`] runs, and DWM rejects
/// a handle that is no window with an error instead of touching it.
#[expect(
    clippy::undocumented_unsafe_blocks,
    reason = "the Safety section of this function documents its one unsafe block"
)]
fn set(hwnd: HWND, attribute: DWMWINDOWATTRIBUTE, value: u32) {
    let Ok(size) = u32::try_from(size_of_val(&value)) else {
        return;
    };
    let _ignored = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            attribute.cast_unsigned(),
            (&raw const value).cast::<c_void>(),
            size,
        )
    };
}

/// Returns `color` as a Win32 `COLORREF`, `0x00BBGGRR`.
const fn colorref(color: Color32) -> u32 {
    u32::from_le_bytes([color.r(), color.g(), color.b(), 0])
}

#[cfg(test)]
mod tests {
    use egui::Color32;

    use super::colorref;

    #[test]
    fn a_colorref_holds_blue_green_red_from_the_high_byte_down() {
        let orange = Color32::from_rgb(0xE7, 0x7E, 0x23);

        assert_eq!(colorref(orange), 0x0023_7EE7, "0x00BBGGRR");
    }
}
