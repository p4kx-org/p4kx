// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

pub(super) const MOUNTS: &[&str] = &[
    "Base_Strut_Right",
    "Base_Strut_Left",
    "Piston_Base_Front_Right",
    "Piston_Base_Front_Left",
    "Pivot_Base_Front_Right",
    "Piston_Pivot_Front_Left",
    "Piston_Base_Rear_Right",
    "Piston_Base_Rear_Left",
    "Piston_Pivot_Rear_Right",
    "Piston_Pivot_Rear_Left",
    "Vtol_Platform_Right",
    "Vtol_Platform_Left",
    "Vtol_Rear_Right",
    "Vtol_Rear_Left",
];

pub(super) const GRID: &[&str] = &["Object008"];
pub(super) const CRADLE: &[&str] = &["Cage", "Cage_hiDef", "Cage_Pom"];

pub(super) const FORWARD: &[&str] = &[
    "thruster_front_vtol_left",
    "DMG_vtol_FrontLeft",
    "thruster_front_vtol_right",
    "DMG_vtol_FrontRight",
];

pub(super) struct ArgoShells {
    mole: Vec<&'static str>,
    moth: Vec<&'static str>,
}

impl ArgoShells {
    pub(super) fn new() -> Self {
        let sides = &["Front_Bot", "Rear_Side_Pods", "Dmg_Rear"];
        Self {
            mole: [
                MOUNTS,
                &["Front", "Front_Top", "Rear"],
                sides,
                FORWARD,
                CRADLE,
            ]
            .concat(),
            moth: [MOUNTS, sides, FORWARD, GRID].concat(),
        }
    }

    pub(super) fn cases(&self) -> [(&'static str, u32, &[&'static str]); 4] {
        [
            ("ARGO_MOLE", 3, &self.mole),
            ("ARGO_MOLE_BTALA", 3, &self.mole),
            ("ARGO_MOLE_Teach", 3, &self.mole),
            ("ARGO_MOTH", 3, &self.moth),
        ]
    }
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn side_pods_and_forward_lift_panels_keep_their_sources() -> Result<(), Box<dyn std::error::Error>>
{
    use p4kx_extraction::{Archive, DataForgeEntry};
    use p4kx_testkit::{real_archive_key, real_archive_path};

    use crate::{ArchiveFiles, ArchiveModels, LoadoutResolver};

    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    for (name, level, nodes) in ArgoShells::new().cases() {
        let assembly = super::joints::hull(&mut resolver, &models, name, level)?;
        super::check_sources(assembly.root().ok_or("hull")?, &models, level, nodes)?;
    }
    Ok(())
}
