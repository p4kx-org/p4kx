// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::error::Error;

use p4kx_chunks::ChunkFile;
use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_model::{CompanionError, CompanionPath, MaterialLibrary, Model, Transform};
use p4kx_testkit::{TestModel, TestNode, real_archive_key, real_archive_path};

use super::{joints, painted_flap, source_checks, support_model};
use crate::build_shell::{hierarchy, pair, roof, supports};
use crate::{ArchiveFiles, ArchiveModels, LoadoutResolver, ModelProvider};

const LINING: &str = "Front_2D_dmg";

fn exterior() -> Result<MaterialLibrary, Box<dyn Error>> {
    Ok(MaterialLibrary::parse(
        "objects/spaceships/ships/orig/600i/exterior/orig_600i_exterior",
        br#"<Material><SubMaterials>
        <Material Name="white_metal" Shader="HardSurface"/>
        <Material Name="tech_greeble" Shader="Illum"/>
        <Material Name="damage_greeble" Shader="Illum"/>
        <Material Name="heat_sheild" Shader="Illum"/>
        </SubMaterials></Material>"#,
    )?)
}

fn roof_model() -> Result<Model, Box<dyn Error>> {
    let nodes = [
        ("Nose", None),
        ("Front", Some(0)),
        ("underpanel_front_a", Some(1)),
        (LINING, Some(1)),
    ]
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
        .with_lod(TestModel::cube());
    let chunks = ChunkFile::parse(fixture.cgf())?;
    let mut read = |path: CompanionPath<'_>| -> Result<Option<Vec<u8>>, CompanionError> {
        Ok(match path {
            CompanionPath::Sibling("shell.cgfm") => Some(fixture.cgfm()),
            CompanionPath::Sibling("shell_lod1.cgfm") => fixture.lod_cgfm(1),
            _ => None,
        })
    };
    let mut model = Model::read("shell.cgf", &chunks, &mut read)?;
    model.name = "ORIG_600i.cga".into();
    let front = hierarchy::unique(&model, "Front").ok_or("front")?;
    let node = model.nodes.get_mut(front).ok_or("front node")?;
    node.properties = vec![("class".into(), "AnimatedJoint".into())];
    for lod in &mut model.lods {
        let template = lod.meshes.pop().ok_or("template")?;
        let mut panel = painted_flap(&template, front, &[(1, 1)])?;
        panel.indices = vec![0, 1, 2, 0, 2, 3];
        panel.positions = square(0.);
        let mut bay = panel.clone();
        bay.node = 2;
        lod.meshes = vec![panel, bay];
        if lod.level == 0 {
            let mut lining = painted_flap(&template, 3, &[(1, 0); 4])?;
            lining.positions = square(-0.01);
            lining.indices = vec![0, 1, 4, 1, 2, 4, 2, 3, 4, 3, 0, 4];
            lod.meshes.push(lining);
        }
    }
    Ok(model)
}

fn square(z: f32) -> Vec<[f32; 3]> {
    vec![
        [0., 0., z],
        [1., 0., z],
        [1., 1., z],
        [0., 1., z],
        [0.5, 0.5, z],
    ]
}

#[test]
fn the_insert_must_fit_the_budget_and_stay_under_the_selected_skin() -> Result<(), Box<dyn Error>> {
    let model = roof_model()?;
    let library = exterior()?;
    let [fine, coarse] = model.lods.as_slice() else {
        return Err("two levels".into());
    };
    let choose = |detail, spare| {
        let group = supports::find(&model, coarse, &library)?;
        group.select(&model, coarse, detail, &library, spare)
    };
    let inner = hierarchy::unique(&model, LINING).ok_or("lining")?;
    let budget = pair::mesh(fine, inner).ok_or("source")?.positions.len();
    assert_eq!(choose(fine, budget), Some([inner].into()));
    assert!(choose(fine, budget - 1).is_none());
    let mut raised = fine.clone();
    raised.meshes.last_mut().ok_or("lining")?.positions = square(0.01);
    assert!(choose(&raised, budget).is_none());
    Ok(())
}

#[test]
fn lining_requires_four_distinct_opaque_surfaces() -> Result<(), Box<dyn Error>> {
    let model = support_model()?;
    let template = model
        .lods
        .first()
        .and_then(|lod| lod.meshes.first())
        .ok_or("surface")?;
    let mut mesh = painted_flap(template, 0, &[(1, 0); 4])?;
    let mut library = exterior()?;
    assert!(roof::complete(&mesh, &library));
    library.materials.last_mut().ok_or("shield")?.opacity = 0.5;
    assert!(!roof::complete(&mesh, &library));
    library.materials.last_mut().ok_or("shield")?.opacity = 1.;
    mesh.submeshes.last_mut().ok_or("shield")?.material_id = 1;
    assert!(!roof::complete(&mesh, &library));
    mesh.submeshes.last_mut().ok_or("shield")?.material_id = 3;
    mesh.submeshes.first_mut().ok_or("metal")?.index_count = 0;
    assert!(!roof::complete(&mesh, &library));
    Ok(())
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn touring_keeps_the_selected_shell_and_recovers_only_the_roof_lining() -> Result<(), Box<dyn Error>>
{
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    for ship in ["ORIG_600i_Touring", "ORIG_600i_Executive_Edition"] {
        let assembly = joints::hull(&mut resolver, &models, ship, 0)?;
        let base = assembly.root().ok_or("hull")?;
        let path = base.geometry().ok_or("path")?;
        let original = models.model(path, 0)?.model;
        let reference = original.lods.first().ok_or("reference")?;
        source_checks::provenance(base, &original, reference, &BTreeMap::new())?;
        let node = hierarchy::unique(&original, LINING).ok_or("lining")?;
        for level in 1..=3 {
            let assembly = joints::hull(&mut resolver, &models, ship, level)?;
            let hull = assembly.root().ok_or("hull")?;
            let model = hull.model().ok_or("model")?;
            let library = hull.materials().library().ok_or("materials")?;
            let result = model.lods.first().ok_or("assembly")?;
            let mut raw = models.model(path, level)?.model;
            let source = raw.lods.first().ok_or("source")?;
            assert!(pair::mesh(source, node).is_none());
            source_checks::provenance(hull, model, source, &BTreeMap::from([(LINING, reference)]))?;
            source_checks::budget(&raw, &original, result, library, &[LINING])?;
            assert!(supports::find(model, result, library).is_none());
            let group = supports::find(&raw, source, library).ok_or("group")?;
            raw.nodes.get_mut(node).ok_or("lining")?.transform.rows[2][3] += 100.0;
            assert!(
                group
                    .select(&raw, source, reference, library, usize::MAX)
                    .is_none()
            );
            raw.nodes.get_mut(node).ok_or("lining")?.parent = None;
            assert!(supports::find(&raw, source, library).is_none());
        }
    }
    Ok(())
}
