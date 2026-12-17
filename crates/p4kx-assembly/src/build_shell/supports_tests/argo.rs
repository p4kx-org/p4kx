// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::build_shell::{pair, supports};
use crate::{ArchiveModels, ModelProvider, Part};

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

const GRID: &[&str] = &["Object008"];
const CRADLE: &[&str] = &["Cage", "Cage_hiDef", "Cage_Pom"];
const FLOOR: &[&str] = &["Front_Bot"];
const PODS: &[&str] = &["Rear_Side_Pods", "Dmg_Rear"];
const UPPER: &[&str] = &["Thruster_Top_Left", "Thruster_Top_Right"];
const LOWER: &[&str] = &["Thruster_Bot_Left", "Thruster_Bot_Right"];

const FORWARD: &[&str] = &[
    "thruster_front_vtol_left",
    "DMG_vtol_FrontLeft",
    "thruster_front_vtol_right",
    "DMG_vtol_FrontRight",
];

pub(super) const MOLE_GROUPS: [&[&str]; 7] = [
    &["Front", "Front_Top", "Rear"],
    FLOOR,
    PODS,
    FORWARD,
    CRADLE,
    UPPER,
    LOWER,
];
pub(super) const MOTH_GROUPS: [&[&str]; 4] = [FLOOR, PODS, FORWARD, GRID];

pub(super) struct ArgoShells {
    mole: Vec<&'static str>,
    moth: Vec<&'static str>,
}

impl ArgoShells {
    pub(super) fn new() -> Self {
        Self {
            mole: [MOUNTS, &MOLE_GROUPS.concat()].concat(),
            moth: [MOUNTS, &MOTH_GROUPS.concat()].concat(),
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

fn check_unpaired(
    root: &Part,
    models: &ArchiveModels<'_>,
    nodes: &[&str],
) -> Result<(), Box<dyn std::error::Error>> {
    let path = root.geometry().ok_or("geometry")?;
    let library = root.materials().library().ok_or("material library")?;
    let raw = models.model(path, 3)?;
    let model = &raw.model;
    let coarse = model.lods.first().ok_or("coarse level")?;
    let mut source = models.model(path, 2)?;
    let fine = source.model.lods.first_mut().ok_or("reference level")?;
    let mut expected = super::source_checks::required_nodes(model, nodes)?;
    for row in [UPPER, LOWER] {
        let housings = super::source_checks::required_nodes(model, row)?;
        let mesh = fine
            .meshes
            .iter_mut()
            .find(|mesh| housings.contains(&mesh.node))
            .ok_or("aft housing")?;
        // Keep the material list and vertex cost intact while removing one visible stripe.
        for sub in &mesh.submeshes {
            if pair::opaque(library, sub.material_id) == Some("tertiary_paint") {
                mesh.indices
                    .get_mut(sub.first_index..sub.first_index + sub.index_count)
                    .ok_or("paint range")?
                    .fill(0);
            }
        }
        for node in housings {
            assert!(expected.remove(&node));
        }
        let selected = supports::find(model, coarse, library)
            .and_then(|group| group.select(model, coarse, fine, library, usize::MAX))
            .ok_or("aft supports")?;
        assert_eq!(selected, expected, "{row:?} needs both stripes");
    }
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn side_pods_and_forward_lift_panels_keep_their_sources() -> Result<(), Box<dyn std::error::Error>>
{
    use p4kx_extraction::{Archive, DataForgeEntry};
    use p4kx_testkit::{real_archive_key, real_archive_path};

    use crate::{ArchiveFiles, LoadoutResolver};

    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    for (name, level, nodes) in ArgoShells::new().cases() {
        let assembly = super::joints::hull(&mut resolver, &models, name, level)?;
        let root = assembly.root().ok_or("hull")?;
        super::check_sources(root, &models, level, nodes)?;
        if name == "ARGO_MOLE" {
            check_unpaired(root, &models, nodes)?;
        }
    }
    Ok(())
}
