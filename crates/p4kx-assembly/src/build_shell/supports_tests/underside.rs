// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::{real_archive_key, real_archive_path};

use super::joints;
use crate::{ArchiveFiles, ArchiveModels, LoadoutResolver};

pub(super) const TERRAPIN_GROUPS: [&[&str]; 4] = [
    &["Flap_Top_left", "Flap_Top_right"],
    &[
        "terrapin_thruster_main_front_left",
        "dmg_terrapin_thruster_main_front_left",
        "terrapin_thruster_main_front_right",
        "dmg_terrapin_thruster_main_front_right",
        "terrapin_thruster_main_rear_left",
        "dmg_terrapin_thruster_main_rear_left",
        "terrapin_thruster_main_rear_right",
        "dmg_terrapin_thruster_main_rear_right",
    ],
    &["nose", "dmg_nose"],
    &[
        "Body_Bottom",
        "dmg_Body_Bottom",
        "vent_flap_bottom_left",
        "vent_flap_bottom_right",
    ],
];

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn anvil_undersides_retain_recesses_and_cover_the_lining() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    joints::matched_sources(&mut resolver, &models, "ANVL_Hornet_F7A_Mk1", &["Body"])?;
    let panels = TERRAPIN_GROUPS.concat();
    for ship in [
        "ANVL_Terrapin_Medic",
        "ANVL_Terrapin_Medic_Collector_Medic",
        "ANVL_Terrapin",
    ] {
        joints::matched_sources(&mut resolver, &models, ship, &panels)?;
    }
    Ok(())
}
