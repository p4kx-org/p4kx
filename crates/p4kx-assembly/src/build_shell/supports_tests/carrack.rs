// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::{real_archive_key, real_archive_path};

use super::joints;
use crate::{ArchiveFiles, ArchiveModels, LoadoutResolver};

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn carrack_panels_match_the_opposite_wing() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    let nodes = ["Wings_R", "rear"];
    let edition = "ANVL_Carrack_BIS2950";
    if resolver.entities().by_class_name(edition).is_some() {
        joints::matched_sources(&mut resolver, &models, edition, &nodes)?;
    }
    for ship in ["ANVL_Carrack", "ANVL_Carrack_Expedition"] {
        joints::matched_sources(&mut resolver, &models, ship, &nodes)?;
    }
    Ok(())
}
