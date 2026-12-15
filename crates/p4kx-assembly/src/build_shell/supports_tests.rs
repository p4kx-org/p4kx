// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the complete mechanical groups and the provenance of every shell mesh.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

use p4kx_chunks::ChunkFile;
use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_model::{CompanionError, CompanionPath, Lod, MaterialLibrary, Mesh, Model, ModelFile};
use p4kx_testkit::{TestModel, real_archive_key, real_archive_path};

use crate::{
    ArchiveFiles, ArchiveModels, Assembly, AssemblyOptions, LoadoutResolver, ModelProvider, Part,
};

const GUARDS: &[&str] = &[
    "geo_lg_upper_plate",
    "anim_foot_shin_lower",
    "anim_foot_shin_upper",
    "anim_foot_shin_upper_fold",
    "geo_outer_guard_rotate",
];
const WINGS: &[&str] = &[
    "dbr_wing_top_right_piece_003",
    "dbr_wing_top_right_piece_004",
    "dbr_wing_top_right_piece_005",
    "dbr_wing_top_left_piece_001",
    "dbr_wing_top_left_piece_002",
    "dbr_wing_bottom_right_piece_002",
    "body",
];
const MOUNTS: &[&str] = &[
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

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn supports_keep_original_geometry_and_sources() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    for (entity, level, names) in [
        (
            "MISC_Freelancer",
            3,
            &["WingFlap_Right", "Wingflap_Left", "Wing_Right", "Wing_Left"][..],
        ),
        ("GAMA_Hyun", 3, GUARDS),
        ("GAMA_Railen", 3, WINGS),
        ("GLSN_Shiv", 2, &["dbr_Body_Right_addon"][..]),
        ("GLSN_Shiv", 3, &super::split_panel::NACELLES[..]),
        ("ARGO_MOLE", 3, MOUNTS),
        ("ARGO_MOLE_BTALA", 3, MOUNTS),
        ("ARGO_MOLE_Teach", 3, MOUNTS),
        ("ARGO_MOTH", 3, MOUNTS),
    ] {
        let record = resolver.entities().find(entity)?;
        let tree = resolver.resolve(&record)?;
        let options = AssemblyOptions::default().with_lod(level);
        let assembly = Assembly::build(&tree, &models, &options)?;
        check_sources(assembly.root().ok_or("root")?, &models, level, names)?;
    }
    Ok(())
}

fn check_provenance(
    root: &Part,
    model: &Model,
    selected: &Lod,
    expected: &BTreeMap<&str, &Lod>,
) -> Result<(), Box<dyn Error>> {
    let path = root.geometry().ok_or("path")?;
    let lod = model.lods.first().ok_or("assembly level")?;
    assert_eq!(lod.level, selected.level, "{path}");
    assert!(lod.meshes.is_sorted_by_key(|mesh| mesh.node));
    let mut restored = 0;
    for mesh in &lod.meshes {
        let name = &model.nodes.get(mesh.node).ok_or("node")?.name;
        let origin = mesh.origin().ok_or("source")?;
        let source = if let Some(&original) = expected.get(name.as_str()) {
            restored += 1;
            original
        } else {
            selected
        };
        assert_eq!(origin.lod, source.level, "{path} {name}");
        assert!(source.meshes.contains(mesh), "{path} {name}");
        assert!(model.chunks.iter().any(|chunk| origin.matches_chunk(chunk)));
        let backing = root
            .model_archive_sources()
            .iter()
            .filter(|s| s.file() == origin.file && s.origin().is_some() && s.supplies(model));
        assert_eq!(backing.count(), 1, "{name}");
    }
    assert_eq!(restored, expected.len(), "{path}");
    Ok(())
}

fn check_budget(
    raw: &Model,
    finer: &Model,
    lod: &Lod,
    lib: &MaterialLibrary,
    names: &[&str],
) -> Result<(), Box<dyn Error>> {
    let selected = raw.lods.first().ok_or("source level")?;
    let fine = finer.lods.first().ok_or("finer level")?;
    let mut added = 0;
    for mesh in &lod.meshes {
        if mesh.origin().ok_or("mesh source")?.lod == fine.level {
            let current = super::pair::mesh(selected, mesh.node).map_or(0, |m| m.positions.len());
            added += mesh
                .positions
                .len()
                .checked_sub(current)
                .ok_or("extra vertices")?;
        }
    }
    let select = |budget| {
        super::replacements(
            super::candidates(raw, lib),
            raw,
            finer,
            lib,
            ModelFile::LodGeometry(fine.level),
            budget,
        )
    };
    let partial = select(added.checked_sub(1).ok_or("empty group")?);
    if names.contains(&"Wing_Right") {
        let flaps = raw
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(id, node)| {
                matches!(node.name.as_str(), "WingFlap_Right" | "Wingflap_Left").then_some(id)
            })
            .collect::<BTreeSet<_>>();
        assert_eq!(partial, flaps, "{names:?} only the flap pair fits");
        let flap_cost =
            super::supports::cost(&flaps, raw, selected, fine, lib).ok_or("flap cost")?;
        assert_eq!(select(flap_cost), flaps, "{names:?} exact flap budget");
        assert!(
            select(flap_cost.checked_sub(1).ok_or("flap group")?).is_empty(),
            "{names:?} both flaps required"
        );
    } else if names.contains(&"body") {
        let body = super::hierarchy::unique(raw, "body").ok_or("body")?;
        let panels = select(added)
            .into_iter()
            .filter(|&id| id != body)
            .collect::<BTreeSet<_>>();
        assert_eq!(panels.len() + 1, names.len(), "{names:?}");
        assert_eq!(partial, panels, "{names:?} only the wing shells fit");
        let cost = super::supports::cost(&panels, raw, selected, fine, lib).ok_or("panel cost")?;
        assert_eq!(select(cost), panels);
        assert!(select(cost.checked_sub(1).ok_or("panel group")?).is_empty());
    } else {
        assert!(partial.is_empty(), "{names:?} entire group required");
    }
    assert_eq!(select(added).len(), names.len(), "{names:?}");
    Ok(())
}

fn check_sources(
    root: &Part,
    models: &ArchiveModels<'_>,
    level: u32,
    names: &[&str],
) -> Result<(), Box<dyn Error>> {
    let path = root.geometry().ok_or("path")?;
    let raw = models.model(path, level)?;
    let finer = models.model(path, level - 1)?;
    let selected = raw.model.lods.first().ok_or("source level")?;
    let fine = finer.model.lods.first().ok_or("finer level")?;
    let model = root.model().ok_or("model")?;
    let lod = model.lods.first().ok_or("assembly level")?;
    let mut expected: BTreeMap<_, _> = names.iter().map(|&name| (name, fine)).collect();
    let shoulder;
    if names == super::split_panel::NACELLES {
        shoulder = models.model(path, 1)?;
        expected.insert(
            "dbr_Body_Right_addon",
            shoulder.model.lods.first().ok_or("lining")?,
        );
    }
    check_provenance(root, model, selected, &expected)?;
    let lib = root.materials().library().ok_or("material library")?;
    check_budget(&raw.model, &finer.model, lod, lib, names)?;
    if names == super::split_panel::NACELLES {
        let target = *expected.get("dbr_Body_Right_addon").ok_or("shoulder")?;
        let panel =
            super::shoulder::Shoulder::find(&raw.model, selected, lib).ok_or("right panel")?;
        let node = panel
            .replacement(selected, target, lib, usize::MAX)
            .ok_or("lined panel")?;
        let original = super::pair::mesh(target, node).ok_or("source panel")?;
        let coarse = super::pair::mesh(selected, node).ok_or("simplified panel")?;
        let extra = original
            .positions
            .len()
            .checked_sub(coarse.positions.len())
            .ok_or("panel cost")?;
        assert_eq!(panel.replacement(selected, target, lib, extra), Some(node));
        assert!(
            panel
                .replacement(selected, target, lib, extra.checked_sub(1).ok_or("panel")?)
                .is_none()
        );
        assert!(panel.replacement(selected, fine, lib, extra).is_none());
        assert!(super::shoulder::Shoulder::find(model, lod, lib).is_none());
    }
    assert!(super::supports::find(model, lod, lib).is_none());
    let next = super::supports::find(&finer.model, fine, lib);
    if names == super::split_panel::NACELLES {
        assert!(matches!(next, Some(super::supports::Group::Shoulder(_))));
    } else {
        assert!(next.is_none());
    }
    assert!(
        selected
            .meshes
            .iter()
            .all(|mesh| super::pair::mesh(lod, mesh.node).is_some())
    );
    Ok(())
}

fn support_model() -> Result<Model, Box<dyn Error>> {
    let chunks = ChunkFile::parse(TestModel::cube().single_file().cgf())?;
    let mut companions =
        |_: CompanionPath<'_>| -> Result<Option<Vec<u8>>, CompanionError> { Ok(None) };
    Ok(Model::read("supports.cgf", &chunks, &mut companions)?)
}

fn painted_flap(
    template: &Mesh,
    node: usize,
    ranges: &[(usize, usize)],
) -> Result<Mesh, Box<dyn Error>> {
    let mut mesh = template.clone();
    mesh.node = node;
    mesh.uvs = vec![[0.9, 0.0]; mesh.positions.len()];
    let [_, _, _, outside, ..] = mesh.uvs.as_mut_slice() else {
        return Err("four flap corners".into());
    };
    *outside = [0.2, 0.0];
    mesh.indices.clear();
    let mut range = mesh.submeshes.pop().ok_or("material range")?;
    mesh.submeshes.clear();
    for (slot, &(body, strip)) in ranges.iter().enumerate() {
        range.material_id = u16::try_from(slot)?;
        range.first_index = mesh.indices.len();
        mesh.indices
            .extend(std::iter::repeat_n([0, 1, 3], body).flatten());
        mesh.indices
            .extend(std::iter::repeat_n([0, 1, 2], strip).flatten());
        range.index_count = mesh.indices.len() - range.first_index;
        mesh.submeshes.push(range);
    }
    Ok(mesh)
}

#[test]
fn flap_requires_the_misassigned_strip_and_both_finer_finishes() -> Result<(), Box<dyn Error>> {
    let mut coarse = support_model()?.lods.pop().ok_or("level")?;
    let template = coarse.meshes.pop().ok_or("flap")?;
    coarse.level = 3;
    coarse.meshes.clear();
    let mut fine = coarse.clone();
    fine.level = 2;
    coarse
        .meshes
        .push(painted_flap(&template, 0, &[(24, 0), (12, 0), (0, 24)])?);
    coarse
        .meshes
        .push(painted_flap(&template, 1, &[(25, 0), (11, 24)])?);
    let complete = &[(56, 0), (31, 0), (0, 132), (1, 0)];
    for node in 0..2 {
        fine.meshes.push(painted_flap(&template, node, complete)?);
    }
    let mut library = MaterialLibrary::parse(
        "Objects/Spaceships/Ships/MISC/Freelancer_v2/misc_freelancer_mis_ext",
        br#"<Material><SubMaterials>
        <Material Name="metal_painted_green_light" Shader="HardSurface"/>
        <Material Name="metal_painted_green_dark" Shader="HardSurface"/>
        <Material Name="metal_painted_light" Shader="HardSurface"/>
        <Material Name="internal_structure" Shader="Illum"/>
        </SubMaterials></Material>"#,
    )?;
    let matches =
        |a: &Lod, b: &Lod, lib: &MaterialLibrary| super::flap::restored([0, 1], a, b, lib);
    assert!(matches(&coarse, &fine, &library));
    assert!(!super::flap::restored([1, 0], &coarse, &fine, &library));
    let exterior = std::mem::take(&mut library.path);
    assert!(!matches(&coarse, &fine, &library));
    library.path = exterior;
    let left = fine.meshes.pop().ok_or("left flap")?;
    assert!(!matches(&coarse, &fine, &library));
    fine.meshes.push(left);
    coarse
        .meshes
        .last_mut()
        .ok_or("left flap")?
        .uvs
        .fill([0.2, 0.0]);
    assert!(!matches(&coarse, &fine, &library));
    Ok(())
}

#[test]
fn supports_reject_an_incomplete_or_unusable_group() -> Result<(), Box<dyn Error>> {
    let mut model = support_model()?;
    let mut coarse = model.lods.pop().ok_or("level")?;
    let mut mesh = coarse.meshes.pop().ok_or("mesh")?;
    coarse.level = 3;
    let mut fine = coarse.clone();
    fine.level = 2;
    let library = MaterialLibrary::parse(
        "supports.mtl",
        br#"<Material Name="Metal" Shader="HardSurface"/>"#,
    )?;
    let nodes = BTreeSet::from([0, 1]);
    for sub in &mut mesh.submeshes {
        sub.material_id = 0;
    }
    mesh.node = 0;
    fine.meshes.push(mesh.clone());
    assert_eq!(
        super::supports::cost(&nodes, &model, &coarse, &fine, &library),
        None
    );
    mesh.node = 1;
    fine.meshes.push(mesh);
    assert_eq!(
        super::supports::cost(&nodes, &model, &coarse, &fine, &library),
        Some(fine.vertex_count())
    );
    fine.meshes
        .last_mut()
        .ok_or("support")?
        .non_finite_primary_uvs = 1;
    assert_eq!(
        super::supports::cost(&nodes, &model, &coarse, &fine, &library),
        None
    );
    Ok(())
}

#[test]
fn nacelle_requires_a_separate_painted_surface_in_the_finer_mesh() -> Result<(), Box<dyn Error>> {
    let mut model = support_model()?;
    let mut fine = model
        .lods
        .pop()
        .ok_or("level")?
        .meshes
        .pop()
        .ok_or("mesh")?;
    let [a, b] = fine.submeshes.as_mut_slice() else {
        return Err("two material ranges".into());
    };
    a.material_id = 0;
    b.material_id = 1;
    let library = MaterialLibrary::parse(
        "panel.mtl",
        br#"<Material><SubMaterials>
        <Material Name="dark_grey_Paint" Shader="HardSurface"/>
        <Material Name="internal_pom" Shader="Illum"/>
        </SubMaterials></Material>"#,
    )?;
    let mut coarse = fine.clone();
    let [a, b] = coarse.submeshes.as_mut_slice() else {
        return Err("two material ranges".into());
    };
    b.first_index = a.first_index;
    b.index_count = a.index_count;
    assert!(super::split_panel::separated(&coarse, &fine, &library));
    assert!(!super::split_panel::separated(&coarse, &coarse, &library));
    assert!(!super::split_panel::separated(&fine, &fine, &library));
    fine.submeshes.truncate(1);
    assert!(!super::split_panel::separated(&coarse, &fine, &library));
    Ok(())
}

#[test]
fn wing_shells_require_both_opaque_finishes() -> Result<(), Box<dyn Error>> {
    let mut model = support_model()?;
    let mut coarse = model.lods.pop().ok_or("level")?;
    let mut mesh = coarse.meshes.pop().ok_or("shell")?;
    coarse.level = 3;
    let mut fine = coarse.clone();
    fine.level = 2;
    let nodes = BTreeSet::from([mesh.node]);
    model.nodes.get_mut(mesh.node).ok_or("node")?.name = WINGS.first().ok_or("wing")?.to_string();
    for (number, sub) in mesh.submeshes.iter_mut().enumerate() {
        sub.material_id = u16::try_from(number)?;
    }
    fine.meshes.push(mesh);
    let library = MaterialLibrary::parse(
        "wing.mtl",
        br#"<Material><SubMaterials>
        <Material Name="Painted_Panel_Dark" Shader="HardSurface"/>
        <Material Name="Stone_Primary" Shader="HardSurface"/>
        </SubMaterials></Material>"#,
    )?;
    assert_eq!(
        super::supports::cost(&nodes, &model, &coarse, &fine, &library),
        Some(fine.vertex_count())
    );
    let mut invalid = library;
    invalid.materials.last_mut().ok_or("stone")?.opacity = 0.5;
    assert_eq!(
        super::supports::cost(&nodes, &model, &coarse, &fine, &invalid),
        None
    );
    Ok(())
}
