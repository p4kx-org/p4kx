// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Runs one P4KX per-user MSI PATH action.

#![cfg_attr(windows, windows_subsystem = "windows")]

use msi_path_guard::InvalidInstallerId;

fn main() -> Result<(), InvalidInstallerId> {
    let installer = p4kx_msi_path::installer_id()?;
    std::process::exit(msi_path_guard::run(&installer));
}
