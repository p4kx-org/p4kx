// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_assembly::{Interior, InteriorOptions, InteriorPart};
use p4kx_testkit::{
    INTERIOR_ROOT, SOC_IDENTITY, TestContainer, TestEntry, TestModel, TestMtl, TestMtlMaterial,
    TestObjectContainer, TestSoc,
};

use crate::assembly_support::{self, TestResult};

const REPEATED: &str = r"data\DATA/objects/panel.cgf";
const NORMAL: &str = "objects/panel.cgf";
const BRUSH: &str = "data/ObjectContainers/Ships/test/ship_interior//Brush/panel.cgf";
const LOCAL: &str = r"ship_interior\brush\panel.cgf";

fn build_room(
    soc: &TestSoc,
    container: TestContainer,
    mut entries: Vec<TestEntry>,
) -> Result<Interior, Box<dyn Error>> {
    let room = TestObjectContainer::new("ship_interior").stream("room.soc");
    let container = container
        .entry(TestEntry::stored("ship_interior.xml", room.xml()))
        .entry(TestEntry::stored("room.soc", soc.bytes()));
    entries.push(TestEntry::stored(INTERIOR_ROOT, container.build()));
    let fixture = assembly_support::fixture(entries)?;
    super::build_in(&fixture.path, &InteriorOptions::default())
}

fn room(extra: Vec<TestEntry>) -> Result<Interior, Box<dyn Error>> {
    let soc = TestSoc::new()
        .model(REPEATED)
        .model(NORMAL)
        .object(0, SOC_IDENTITY)
        .object(1, SOC_IDENTITY);
    let normal = TestModel::cube().with_material_library("objects/normal");
    let mut entries = vec![
        TestEntry::stored("Data/objects/panel.cgf", normal.cgf()),
        TestEntry::stored("Data/objects/panel.cgfm", normal.cgfm()),
    ];
    entries.extend(extra);
    build_room(&soc, TestContainer::new(), entries)
}

#[test]
fn a_repeated_prefix_shares_the_normal_model_and_keeps_the_authored_path() -> TestResult {
    let interior = room(Vec::new())?;
    let part = |path| {
        interior
            .parts()
            .iter()
            .find(|p| p.model_path() == Some(path))
            .and_then(InteriorPart::model)
    };
    assert!(std::ptr::eq(
        part(REPEATED).ok_or("repeated path")?,
        part(NORMAL).ok_or("ordinary path")?,
    ));
    assert_eq!(super::issue(&interior, "geometry_missing").len(), 0);
    Ok(())
}

#[test]
fn a_model_at_the_repeated_path_still_wins() -> TestResult {
    let exact = TestModel::cube().with_material_library("objects/exact");
    let interior = room(vec![
        TestEntry::stored("Data/Data/objects/panel.cgf", exact.cgf()),
        TestEntry::stored("Data/Data/objects/panel.cgfm", exact.cgfm()),
    ])?;
    let selected = interior
        .parts()
        .iter()
        .find(|p| p.model_path() == Some(REPEATED))
        .and_then(InteriorPart::model)
        .and_then(|m| m.material_library.as_deref());
    assert_eq!(selected, Some("objects/exact"));
    Ok(())
}

#[test]
fn a_broken_entry_at_the_repeated_path_stays_reported() -> TestResult {
    let interior = room(vec![TestEntry::stored(
        "Data/Data/objects/panel.cgf",
        b"broken".as_slice(),
    )])?;
    assert_eq!(super::issue(&interior, "geometry_unreadable").len(), 1);
    Ok(())
}

#[test]
fn shared_libraries_keep_the_spelling_of_the_first_placed_model() -> TestResult {
    let other = "objects/other.cgf";
    let names = ["objects/Shared", "objects/shared"];
    for (first, second, expected) in [(0, 1, names[0]), (1, 0, names[1])] {
        let soc = TestSoc::new()
            .model(NORMAL)
            .model(other)
            .object(first, SOC_IDENTITY)
            .object(second, SOC_IDENTITY)
            .object(first, SOC_IDENTITY);
        let library = TestMtl::single(&TestMtlMaterial::new("paint")).cryxml();
        let mut entries = vec![TestEntry::stored("Data/objects/shared.mtl", library)];
        for (path, name) in [NORMAL, other].into_iter().zip(names) {
            let model = TestModel::cube().with_material_library(name).single_file();
            entries.push(TestEntry::stored(format!("Data/{path}"), model.cgf()));
        }
        let interior = build_room(&soc, TestContainer::new(), entries)?;
        let mut libraries = interior
            .parts()
            .iter()
            .filter_map(|part| part.materials().library());
        let shared = libraries.next().ok_or("shared library")?;
        assert_eq!(shared.path, expected);
        assert_eq!(
            libraries
                .filter(|library| std::ptr::eq(*library, shared))
                .count(),
            2,
            "both later placements reuse the first library"
        );
    }
    Ok(())
}

#[test]
fn included_material_paths_disambiguate_only_missing_bare_model_libraries() -> TestResult {
    let soc = TestSoc::new()
        .model(NORMAL)
        .material("objects/a/PANEL")
        .material("objects/b/panel.mtl")
        .material("objects/b/other")
        .object_with_selectors(0, SOC_IDENTITY, 1, 0)
        .object_with_selectors(0, SOC_IDENTITY, 0, 0)
        .object_with_selectors(0, SOC_IDENTITY, 2, 0)
        .object(0, SOC_IDENTITY);
    let model = TestModel::cube().with_material_library("Panel");
    let library = TestMtl::single(&TestMtlMaterial::new("paint")).cryxml();
    let a = "Data/objects/a/panel.mtl";
    let b = "Data/objects/b/panel.mtl";
    let sibling = "Data/objects/Panel.mtl";
    let mut entries = vec![
        TestEntry::stored("Data/objects/panel.cgf", model.cgf()),
        TestEntry::stored("Data/objects/panel.cgfm", model.cgfm()),
        TestEntry::stored(a, library.clone()),
        TestEntry::stored(b, library.clone()),
        TestEntry::stored("Data/objects/b/other.mtl", library.clone()),
    ];
    let origin_paths = |interior: &Interior| {
        interior
            .parts()
            .iter()
            .filter(|part| part.model_path() == Some(NORMAL))
            .filter_map(|part| part.material_archive_origins().library())
            .map(|origin| origin.entry().path().to_owned())
            .collect::<Vec<_>>()
    };
    let interior = build_room(&soc, TestContainer::new(), entries.clone())?;
    assert_eq!(
        origin_paths(&interior),
        [b, a],
        "the row chooses the physical library"
    );
    let mut broken = entries.clone();
    broken.push(TestEntry::stored(sibling, b"broken".as_slice()));
    let interior = build_room(&soc, TestContainer::new(), broken)?;
    assert_eq!(
        origin_paths(&interior),
        [sibling; 4],
        "unreadable siblings keep priority"
    );
    entries.push(TestEntry::stored(sibling, library));
    let interior = build_room(&soc, TestContainer::new(), entries)?;
    assert_eq!(
        origin_paths(&interior),
        [sibling; 4],
        "existing siblings keep priority"
    );
    Ok(())
}

#[test]
fn only_layers_used_by_the_placed_mesh_contribute_notices() -> TestResult {
    let absent = TestMtlMaterial::new("unused")
        .layer_with(&[("Name", "Primary"), ("Path", "layers/absent.mtl")]);
    let valid = TestMtlMaterial::new("paint");
    let build = |materials: &[TestMtlMaterial]| {
        room(vec![TestEntry::stored(
            "Data/objects/normal.mtl",
            TestMtl::multi(materials).cryxml(),
        )])
    };
    let unused = build(&[absent.clone(), valid.clone(), valid.clone()])?;
    assert_eq!(super::issue(&unused, "material_library").len(), 0);
    let library = unused
        .parts()
        .iter()
        .find_map(|p| p.materials().library())
        .ok_or("library")?;
    assert_eq!(library.unresolved_layers, ["layers/absent.mtl"]);
    let used = build(&[valid.clone(), valid, absent])?;
    assert_eq!(super::issue(&used, "material_library").len(), 1);
    Ok(())
}

const ROOT: &str = "objects/spaceships/ships/aegs/javelin/interior";

#[test]
fn hangar_materials_require_a_compatible_sibling_and_missing_original() -> TestResult {
    let path = format!("{ROOT}/cargo/cg_airlock_cap.cgf");
    let base = format!("{ROOT}/aegs_javelin");
    let original = format!("{base}_hangar");
    let model = TestModel::cube().with_material_library(&original);
    let soc = TestSoc::new().model(&path).object(0, SOC_IDENTITY);
    let make = |extra: Vec<TestEntry>| {
        let mut files = vec![
            TestEntry::stored(format!("Data/{path}"), model.cgf()),
            TestEntry::stored(format!("Data/{path}m"), model.cgfm()),
        ];
        files.extend(extra);
        build_room(&soc, TestContainer::new(), files)
    };
    let sibling = |count| {
        let names = ["proxy", "base_grey_panels", "base_grey_trims"].map(TestMtlMaterial::new);
        TestEntry::stored(
            format!("Data/{base}.mtl"),
            TestMtl::multi(&names[..count]).cryxml(),
        )
    };
    let selected = make(vec![sibling(3)])?;
    let part = super::named(&selected, "cg_airlock_cap")?;
    assert_eq!(
        part.model().and_then(|m| m.material_library.as_ref()),
        Some(&original)
    );
    assert_eq!(part.materials().library().ok_or("base")?.path, base);
    assert!(part.material_archive_origins().library().is_some());
    let short = make(vec![sibling(2)])?;
    assert_eq!(super::issue(&short, "material_library").len(), 1);
    let broken = make(vec![
        sibling(3),
        TestEntry::stored(format!("Data/{original}.mtl"), b"broken".as_slice()),
    ])?;
    assert_eq!(super::issue(&broken, "material_library").len(), 1);
    let exact = make(vec![
        sibling(3),
        TestEntry::stored(
            format!("Data/{original}.mtl"),
            TestMtl::single(&TestMtlMaterial::new("authored")).cryxml(),
        ),
    ])?;
    assert_eq!(
        super::named(&exact, "cg_airlock_cap")?
            .materials()
            .library()
            .ok_or("original")?
            .path,
        original
    );
    Ok(())
}

#[test]
fn missing_engine_room_floor_uses_the_matching_intact_mesh() -> TestResult {
    let folder = format!("{ROOT}/set_eng_corr");
    let name = "eng_cor_floor_1m_a.cgf";
    let requested = format!("{folder}/dmg/eng_cor_floor_vent_1m_a.cgf");
    let soc = TestSoc::new().model(&requested).object(0, SOC_IDENTITY);
    let model = TestModel::cube();
    let interior = build_room(
        &soc,
        TestContainer::new(),
        vec![
            TestEntry::stored(format!("Data/{folder}/{name}"), model.cgf()),
            TestEntry::stored(format!("Data/{folder}/{name}m"), model.cgfm()),
        ],
    )?;
    let part = super::named(&interior, "eng_cor_floor_vent_1m_a")?;
    assert_eq!(part.model_path(), Some(requested.as_str()));
    assert!(part.model().is_some());
    assert!((part.local().rows[1][1] + 1.0).abs() < f32::EPSILON);
    assert!(!part.model_archive_sources().is_empty());
    Ok(())
}

fn brush_container() -> TestContainer {
    packaged_brush(&TestModel::cube())
}

fn packaged_brush(model: &TestModel) -> TestContainer {
    TestContainer::new()
        .entry(TestEntry::stored(LOCAL, model.cgf()))
        .entry(TestEntry::stored(format!("{LOCAL}m"), model.cgfm()))
}

#[test]
fn a_packaged_brush_resolves_an_engine_library_with_its_physical_origin() -> TestResult {
    let target = r"Engine\EngineAssets\TextureMsg\DefaultSolids.mtl";
    let soc = TestSoc::new().model(BRUSH).object(0, SOC_IDENTITY);
    let model =
        TestModel::cube().with_material_library("engine/engineassets/texturemsg/defaultsolids");
    let library = TestMtl::single(&TestMtlMaterial::new("brush")).cryxml();
    let interior = build_room(
        &soc,
        packaged_brush(&model),
        vec![TestEntry::stored(target, library)],
    )?;
    let brush = interior
        .parts()
        .iter()
        .find(|p| p.model_path() == Some(BRUSH))
        .ok_or("brush")?;
    let origin = brush
        .material_archive_origins()
        .library()
        .ok_or("material origin")?;
    assert_eq!(brush.materials().target(), Some(target));
    assert_eq!(origin.entry().path(), target);
    assert!(origin.ancestors().next().is_none());
    Ok(())
}

#[test]
fn a_broken_packaged_engine_library_cannot_be_masked_by_the_outer_archive() -> TestResult {
    let target = "Engine/EngineAssets/TextureMsg/DefaultSolids.mtl";
    let soc = TestSoc::new().model(BRUSH).object(0, SOC_IDENTITY);
    let model = TestModel::cube().with_material_library("EngineAssets/TextureMsg/DefaultSolids");
    let container = packaged_brush(&model).entry(TestEntry::stored(target, b"broken".as_slice()));
    let library = TestMtl::single(&TestMtlMaterial::new("brush")).cryxml();
    let interior = build_room(&soc, container, vec![TestEntry::stored(target, library)])?;
    assert_eq!(super::issue(&interior, "material_library").len(), 1);
    Ok(())
}

#[test]
fn a_mounted_brush_resolves_in_its_own_container_with_its_companion() -> TestResult {
    let soc = TestSoc::new()
        .model(BRUSH)
        .model(LOCAL)
        .object(0, SOC_IDENTITY)
        .object(1, SOC_IDENTITY);
    let interior = build_room(&soc, brush_container(), Vec::new())?;
    let part = interior
        .parts()
        .iter()
        .find(|p| p.model_path() == Some(BRUSH))
        .ok_or("brush")?;
    let local = interior
        .parts()
        .iter()
        .find(|p| p.model_path() == Some(LOCAL))
        .ok_or("local")?;
    assert!(std::ptr::eq(
        part.model().ok_or("mounted model")?,
        local.model().ok_or("local model")?,
    ));
    let mut paths = Vec::new();
    for source in part.model_archive_sources() {
        let origin = source.origin().ok_or("physical source")?;
        assert_eq!(
            origin
                .ancestors()
                .next()
                .flatten()
                .ok_or("container")?
                .path(),
            INTERIOR_ROOT
        );
        paths.push(origin.entry().path());
    }
    assert!(paths.contains(&LOCAL));
    assert!(paths.contains(&format!("{LOCAL}m").as_str()));
    Ok(())
}

#[test]
fn a_brush_does_not_bind_to_a_same_named_container_in_another_folder() -> TestResult {
    let soc = TestSoc::new()
        .model(BRUSH.replace("Ships/test", "Elsewhere/test"))
        .object(0, SOC_IDENTITY);
    let interior = build_room(&soc, brush_container(), Vec::new())?;
    assert_eq!(super::issue(&interior, "geometry_missing").len(), 1);
    Ok(())
}

#[test]
fn a_brush_cannot_take_a_package_relative_file_from_the_outer_archive() -> TestResult {
    let soc = TestSoc::new().model(BRUSH).object(0, SOC_IDENTITY);
    let outer = TestEntry::stored(LOCAL, TestModel::cube().single_file().cgf());
    let interior = build_room(&soc, TestContainer::new(), vec![outer])?;
    assert_eq!(super::issue(&interior, "geometry_missing").len(), 1);
    Ok(())
}
