// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::path::{Path, PathBuf};

use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, GlobalIniBuilder, TestEntry};

use super::{database, volumes};

/// Writes the fixture Archive into `dir` and returns its path.
pub(crate) fn write_archive(dir: &Path) -> Result<PathBuf, Box<dyn Error>> {
    write(dir, &database(), true)
}

pub(crate) fn write_encrypted_title(dir: &Path) -> Result<PathBuf, Box<dyn Error>> {
    write(dir, &database(), false)
}

pub(crate) fn write_volume_archive(dir: &Path) -> Result<PathBuf, Box<dyn Error>> {
    write(dir, &volumes::database(), true)
}

fn write(
    dir: &Path,
    database: &DataForgeBuilder,
    encrypted_data: bool,
) -> Result<PathBuf, Box<dyn Error>> {
    let path = dir.join("Data.p4k");
    let data = TestEntry::zstd("Data\\Game2.dcb", database.build());
    let title = TestEntry::zstd(
        "Data\\Localization\\english\\global.ini",
        GlobalIniBuilder::new().text("title", "Haul").build(),
    );
    let (data, title) = if encrypted_data {
        (data.encrypted(), title)
    } else {
        (data, title.encrypted())
    };
    ArchiveBuilder::new()
        .entry(data)
        .entry(title)
        .write_to(&path)?;
    Ok(path)
}
