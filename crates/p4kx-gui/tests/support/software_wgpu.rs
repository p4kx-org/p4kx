// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The wgpu setup of the headless GUI tests, shared by the test binaries that include this file.

#![cfg(test)]

#[cfg(windows)]
use std::sync::{Mutex, MutexGuard};

use eframe::egui_wgpu::WgpuSetup;
#[cfg(windows)]
use eframe::egui_wgpu::wgpu::Backends;
use egui_kittest::wgpu;

#[cfg(windows)]
pub(super) static WARP: Mutex<()> = Mutex::new(());

/// Prefers a software adapter and reserves Direct3D 12 for the calling Windows test thread.
/// A backend override excluding Direct3D 12 is preserved.
pub(crate) fn software_wgpu_setup() -> WgpuSetup {
    limited(wgpu::default_wgpu_setup())
}

#[cfg(windows)]
fn limited(mut setup: WgpuSetup) -> WgpuSetup {
    thread_local! {
        // libtest runs each parallel test on its own thread. The setup is consumed before drawing,
        // so keep the guard through teardown of every window on that thread.
        static WARP_ACCESS: MutexGuard<'static, ()> = WARP.lock().expect("WARP test lock poisoned");
    }

    if let WgpuSetup::CreateNew(create) = &mut setup {
        let direct3d = create.instance_descriptor.backends & Backends::DX12;
        if !direct3d.is_empty() {
            WARP_ACCESS.with(|_| create.instance_descriptor.backends = direct3d);
        }
    }
    setup
}

#[cfg(not(windows))]
const fn limited(setup: WgpuSetup) -> WgpuSetup {
    setup
}
