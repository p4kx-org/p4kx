// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Exercises paired upper panels with independently exposed lining backs.

use std::collections::BTreeSet;
use std::error::Error;

use p4kx_chunks::ChunkFile;
use p4kx_model::{CompanionError, CompanionPath, Lod, MaterialLibrary, Mesh, Model};
use p4kx_testkit::TestModel;

use super::Dorsal;

struct Hull {
    model: Model,
    coarse: Lod,
    fine: Lod,
    library: MaterialLibrary,
    body: usize,
}

impl Hull {
    fn new() -> Result<Self, Box<dyn Error>> {
        let fixture = TestModel::cube()
            .with_lod(TestModel::cube())
            .with_lod(TestModel::cube())
            .with_lod(TestModel::cube());
        let chunks = ChunkFile::parse(fixture.cgf())?;
        let mut read = |path: CompanionPath<'_>| -> Result<Option<Vec<u8>>, CompanionError> {
            Ok(match path {
                CompanionPath::Sibling("shell.cgfm") => Some(fixture.cgfm()),
                CompanionPath::Sibling("shell_lod1.cgfm") => fixture.lod_cgfm(1),
                CompanionPath::Sibling("shell_lod2.cgfm") => fixture.lod_cgfm(2),
                CompanionPath::Sibling("shell_lod3.cgfm") => fixture.lod_cgfm(3),
                _ => None,
            })
        };
        let mut model = Model::read("shell.cgf", &chunks, &mut read)?;
        model.name = "KRIG_S65_Stingray.cga".into();
        let mut coarse = model.lods.pop().ok_or("LOD3")?;
        let mut fine = model.lods.pop().ok_or("LOD2")?;
        let body = coarse.meshes.first().ok_or("surface")?.node;
        let part = model.nodes.get_mut(body).ok_or("body")?;
        part.name = "body".into();
        part.properties = vec![
            ("class".into(), "AnimatedJoint".into()),
            ("detach".into(), "True".into()),
        ];
        panels(
            coarse.meshes.first_mut().ok_or("coarse panel")?,
            [0.02; 2],
            false,
        )?;
        panels(
            fine.meshes.first_mut().ok_or("fine panel")?,
            [-0.02; 2],
            true,
        )?;
        let library = MaterialLibrary::parse(
            "Objects/Spaceships/Ships/KRIG/s65_stingray/krig_s65_stingray.mtl",
            br#"<Material><SubMaterials>
            <Material Name="Panel_LF_Paint_Secondary_A" Shader="HardSurface" MtlFlags="2"/>
            <Material Name="Panel_LF_Metal_A" Shader="HardSurface" MtlFlags="2"/>
            <Material Name="Damage_Internal_Tile" Shader="HardSurface" MtlFlags="2"/>
            </SubMaterials></Material>"#,
        )?;
        Ok(Self {
            model,
            coarse,
            fine,
            library,
            body,
        })
    }

    fn select(&self, spare: usize) -> Option<BTreeSet<usize>> {
        Dorsal::find(&self.model, &self.coarse, &self.library)?.replacements(
            &self.model,
            &self.coarse,
            &self.fine,
            &self.library,
            spare,
        )
    }
}

fn panels(mesh: &mut Mesh, [left, right]: [f32; 2], center: bool) -> Result<(), Box<dyn Error>> {
    let mut range = mesh.submeshes.pop().ok_or("material")?;
    mesh.submeshes.clear();
    mesh.positions = vec![
        [-2., -2., 0.],
        [2., -2., 0.],
        [2., 2., 0.],
        [-2., 2., 0.],
        [-2., -2., left],
        [-1., -2., left],
        [-1., 0., left],
        [-2., 0., left],
        [1., -2., right],
        [2., -2., right],
        [2., 0., right],
        [1., 0., right],
    ];
    mesh.indices = if center {
        mesh.positions.push([0., 0., 0.]);
        vec![0, 1, 12, 1, 2, 12, 2, 3, 12, 3, 0, 12]
    } else {
        vec![0, 1, 2, 2, 3, 0]
    };
    range.first_index = 0;
    range.index_count = mesh.indices.len();
    range.material_id = 0;
    mesh.submeshes.push(range);
    for (id, indices) in [(1, [4, 6, 5, 6, 4, 7]), (2, [8, 10, 9, 10, 8, 11])] {
        range.first_index = mesh.indices.len();
        range.index_count = indices.len();
        range.material_id = id;
        mesh.indices.extend(indices);
        mesh.submeshes.push(range);
    }
    Ok(())
}

#[test]
fn bay_cover_requires_a_recessed_lining_and_the_original_pivot() -> Result<(), Box<dyn Error>> {
    let mut hull = Hull::new()?;
    let pivot = hull.model.nodes.len();
    let cover = hull.model.nodes.get_mut(hull.body).ok_or("cover")?;
    let mut joint = cover.clone();
    joint.name = "anim_flap_component_bay".into();
    cover.parent = Some(pivot);
    cover.name = "flap_component_bay".into();
    hull.model.nodes.push(joint);
    hull.library.materials.get_mut(1).ok_or("lining")?.name = "metal_tilable_brown_matte".into();
    let select =
        |h: &Hull, budget| super::bay_cover(&h.model, &h.coarse, &h.fine, &h.library, budget);
    assert_eq!(select(&hull, 0), None);
    assert_eq!(select(&hull, 1), Some(hull.body));
    panels(hull.fine.meshes.first_mut().ok_or("skin")?, [0.02; 2], true)?;
    assert_eq!(select(&hull, 1), None);
    panels(
        hull.fine.meshes.first_mut().ok_or("skin")?,
        [-0.02; 2],
        true,
    )?;
    hull.model.nodes.get_mut(hull.body).ok_or("cover")?.parent = None;
    assert_eq!(select(&hull, 1), None);
    Ok(())
}

#[test]
fn restores_only_the_body_within_budget() -> Result<(), Box<dyn Error>> {
    let hull = Hull::new()?;
    assert_eq!(hull.select(0), None, "one extra vertex required");
    assert_eq!(
        hull.select(1),
        Some(BTreeSet::from([hull.body])),
        "both aft panels restored"
    );
    Ok(())
}

#[test]
fn one_sided_repair_retains_the_selected_mesh() -> Result<(), Box<dyn Error>> {
    let mut hull = Hull::new()?;
    for exposed in [[-0.02, 0.02], [0.02, -0.02]] {
        panels(hull.fine.meshes.first_mut().ok_or("panel")?, exposed, true)?;
        assert_eq!(hull.select(1), None, "lining still exposed at {exposed:?}");
    }
    Ok(())
}

#[test]
fn missing_reference_paint_is_not_a_repair() -> Result<(), Box<dyn Error>> {
    let mut hull = Hull::new()?;
    let reference = hull.fine.meshes.first_mut().ok_or("panel")?;
    reference.submeshes.first_mut().ok_or("paint")?.index_count = 0;
    assert_eq!(hull.select(1), None, "both panels must retain their paint");
    Ok(())
}

#[test]
fn rejects_other_levels_and_masked_linings() -> Result<(), Box<dyn Error>> {
    let mut hull = Hull::new()?;
    hull.coarse.level = 2;
    assert_eq!(hull.select(1), None, "selected level");
    hull.coarse.level = 3;
    hull.fine.level = 1;
    assert_eq!(hull.select(1), None, "reference level");
    hull.fine.level = 2;
    hull.library.materials.last_mut().ok_or("tile")?.alpha_test = 0.5;
    assert_eq!(hull.select(1), None, "masked surface");
    Ok(())
}
