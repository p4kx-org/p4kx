// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks that a missing backing is restored together with every adjoining panel.

use std::collections::BTreeSet;
use std::error::Error;

use p4kx_chunks::ChunkFile;
use p4kx_model::{CompanionError, CompanionPath, Lod, MaterialLibrary, Model, Transform};
use p4kx_testkit::{TestModel, TestNode};

use super::Foredeck;

struct Panels {
    model: Model,
    coarse: Lod,
    fine: Lod,
    library: MaterialLibrary,
}

impl Panels {
    fn new() -> Result<Self, Box<dyn Error>> {
        let nodes = [
            ("Body_Front", None),
            ("Front", Some(0)),
            ("Body", Some(0)),
            ("DM_Body_Front", Some(0)),
            ("DM_Front", Some(1)),
            ("DM_Body", Some(2)),
        ];
        let nodes = nodes
            .into_iter()
            .map(|(name, parent)| TestNode {
                name: name.into(),
                parent,
                local: Transform::IDENTITY.rows,
                kind: 0,
            })
            .collect();
        let fixture = TestModel::cube()
            .with_nodes(nodes)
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
        let mut coarse = model.lods.pop().ok_or("LOD3")?;
        let mut fine = model.lods.pop().ok_or("LOD2")?;
        populate(&mut coarse)?;
        populate(&mut fine)?;
        let library = MaterialLibrary::parse(
            "deck.mtl",
            br#"<Material><SubMaterials>
            <Material Name="EXT_Paint_MF_Primary" Shader="HardSurface" MtlFlags="2"/>
            <Material Name="EXT_Paint_LF_Primary" Shader="HardSurface" MtlFlags="2"/>
            <Material Name="EXT_Paint_LF_Secondary" Shader="HardSurface" MtlFlags="2"/>
            <Material Name="EXT_Paint_LF_Dark_Tertiary" Shader="HardSurface" MtlFlags="2"/>
            <Material Name="internal_damage_pom" Shader="Illum" MtlFlags="2" AlphaTest="0.5"/>
            </SubMaterials></Material>"#,
        )?;
        Ok(Self {
            model,
            coarse,
            fine,
            library,
        })
    }

    fn select(&self, budget: usize) -> Option<BTreeSet<usize>> {
        Foredeck::find(&self.model, &self.coarse, &self.library)?.replacements(
            &self.model,
            &self.coarse,
            &self.fine,
            &self.library,
            budget,
        )
    }
}

fn populate(level: &mut Lod) -> Result<(), Box<dyn Error>> {
    let mut panel = level.meshes.pop().ok_or("panel")?;
    panel.positions = vec![
        [0., 0., 0.],
        [1., 0., 0.],
        [1., 1., 0.],
        [0., 1., 0.],
        [0.5, 0.5, 0.],
    ];
    panel.indices = vec![0, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 4];
    let mut range = *panel.submeshes.first().ok_or("material")?;
    panel.submeshes.clear();
    range.index_count = 3;
    for id in 0..4 {
        range.material_id = id;
        range.first_index = usize::from(id) * 3;
        panel.submeshes.push(range);
    }
    for node in 0..3 {
        panel.node = node;
        level.meshes.push(panel.clone());
    }
    if level.level == 2 {
        range.material_id = 4;
        range.index_count = panel.indices.len();
        range.first_index = 0;
        panel.submeshes = vec![range];
        for point in &mut panel.positions {
            point[2] = -0.01;
        }
        for node in 3..6 {
            panel.node = node;
            level.meshes.push(panel.clone());
        }
    }
    Ok(())
}

#[test]
fn the_three_joint_pairs_are_indivisible() -> Result<(), Box<dyn Error>> {
    let mut panels = Panels::new()?;
    let cost = panels.fine.vertex_count() - panels.coarse.vertex_count();
    assert_eq!(panels.select(cost), Some((0..6).collect()));
    assert!(panels.select(cost - 1).is_none(), "partial budget");
    panels.fine.meshes.pop();
    assert!(panels.select(cost).is_none(), "one missing inner skin");
    Ok(())
}

#[test]
fn both_source_levels_are_required() -> Result<(), Box<dyn Error>> {
    let mut panels = Panels::new()?;
    panels.fine.level = 1;
    assert!(panels.select(usize::MAX).is_none(), "nonadjacent source");
    panels.fine.level = 2;
    panels.coarse.level = 2;
    assert!(
        Foredeck::find(&panels.model, &panels.coarse, &panels.library).is_none(),
        "only the simplified level is eligible"
    );
    Ok(())
}

#[test]
fn a_backing_may_leave_at_most_a_quarter_of_the_rear_paint_exposed() -> Result<(), Box<dyn Error>> {
    let mut panels = Panels::new()?;
    let mut scale = |width| -> Result<_, Box<dyn Error>> {
        let node = panels.model.nodes.last_mut().ok_or("lining")?;
        node.transform.rows[0][0] = width;
        Ok(panels.select(usize::MAX))
    };
    assert!(scale(0.75)?.is_some(), "exactly 75% covered");
    assert!(scale(0.74)?.is_none(), "one more column exposed");
    Ok(())
}

#[test]
fn a_near_rim_cannot_vouch_for_a_distant_centre() -> Result<(), Box<dyn Error>> {
    let mut panels = Panels::new()?;
    for depth in [-1., -0.24] {
        let lining = panels.fine.meshes.last_mut().ok_or("lining")?;
        lining.positions.last_mut().ok_or("centre")?[2] = depth;
        assert!(
            panels.select(usize::MAX).is_none(),
            "only the perimeter is close to the paint at centre depth {depth}"
        );
    }
    Ok(())
}

#[test]
fn a_second_wall_cannot_hide_a_near_backing() -> Result<(), Box<dyn Error>> {
    let mut panels = Panels::new()?;
    let lining = panels.fine.meshes.last_mut().ok_or("lining")?;
    let vertices = lining.positions.len();
    let offset = u32::try_from(vertices)?;
    let indices = lining.indices.len();
    lining.positions.extend_from_within(..);
    for point in lining.positions.iter_mut().skip(vertices) {
        point[2] = -0.2;
    }
    lining.indices.extend_from_within(..);
    for index in lining.indices.iter_mut().skip(indices) {
        *index += offset;
    }
    lining.submeshes.first_mut().ok_or("range")?.index_count = lining.indices.len();
    assert!(
        panels.select(usize::MAX).is_some(),
        "the near wall still supports the paint"
    );
    Ok(())
}

#[test]
fn a_backing_cannot_extend_a_full_panel_width_past_its_parent() -> Result<(), Box<dyn Error>> {
    let mut panels = Panels::new()?;
    let node = panels.model.nodes.last_mut().ok_or("lining")?;
    node.transform.rows[0][0] = 2.;
    assert!(
        panels.select(usize::MAX).is_none(),
        "complete coverage cannot justify a projecting edge"
    );
    Ok(())
}

#[test]
fn the_pair_requires_a_unique_empty_child_of_the_correct_panel() -> Result<(), Box<dyn Error>> {
    let mut panels = Panels::new()?;
    let lining = panels.fine.meshes.last().ok_or("lining")?.clone();
    panels.coarse.meshes.push(lining);
    assert!(panels.select(usize::MAX).is_none(), "already lined");
    panels.coarse.meshes.pop();
    panels.model.nodes.last_mut().ok_or("node")?.parent = Some(0);
    assert!(panels.select(usize::MAX).is_none(), "reparented lining");
    let child = panels.model.nodes.last_mut().ok_or("node")?;
    child.parent = Some(2);
    let duplicate = child.clone();
    panels.model.nodes.push(duplicate);
    assert!(panels.select(usize::MAX).is_none(), "ambiguous lining");
    Ok(())
}

#[test]
fn mask_and_paint_roles_cannot_be_substituted() -> Result<(), Box<dyn Error>> {
    let mut panels = Panels::new()?;
    panels
        .library
        .materials
        .last_mut()
        .ok_or("mask")?
        .alpha_test = 0.;
    assert!(panels.select(usize::MAX).is_none(), "opaque insert");
    panels
        .library
        .materials
        .last_mut()
        .ok_or("mask")?
        .alpha_test = 0.5;
    panels.library.materials.first_mut().ok_or("paint")?.opacity = 0.5;
    assert!(panels.select(usize::MAX).is_none(), "transparent panel");
    Ok(())
}

#[test]
fn only_close_backing_on_the_reverse_side_counts() -> Result<(), Box<dyn Error>> {
    let mut panels = Panels::new()?;
    for offset in [0.01, 0.02, -1.] {
        panels.model.nodes.last_mut().ok_or("node")?.transform.rows[2][3] = offset;
        assert!(
            panels.select(usize::MAX).is_none(),
            "lining offset {offset}"
        );
    }
    panels.model.nodes.last_mut().ok_or("node")?.transform = Transform::IDENTITY;
    let lining = panels.fine.meshes.last_mut().ok_or("lining")?;
    lining.indices.push(u32::MAX);
    lining.submeshes.first_mut().ok_or("range")?.index_count += 1;
    assert!(panels.select(usize::MAX).is_none(), "incomplete triangle");
    Ok(())
}
