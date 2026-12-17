// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;
use std::error::Error;

use p4kx_chunks::ChunkFile;
use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_model::{CompanionError, CompanionPath, MaterialLibrary, Model, ModelFile};
use p4kx_testkit::{TestModel, TestSubmesh};

use crate::{ArchiveFiles, ArchiveModels, Assembly, AssemblyOptions, LoadoutResolver};

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn avenger_wheels_keep_their_materials() -> Result<(), Box<dyn Error>> {
    let path = p4kx_testkit::real_archive_path()?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    for ship in [
        "AEGS_Avenger_Titan",
        "AEGS_Avenger_Stalker",
        "AEGS_Avenger_Warlock",
        "AEGS_Avenger_Titan_Renegade",
    ] {
        let record = resolver.entities().find(ship)?;
        let mut hull = resolver.resolve(&record)?;
        hull.ports.clear();
        for level in [2, 3] {
            let options = AssemblyOptions::default().with_lod(level);
            let assembly = Assembly::build(&hull, &models, &options)?;
            check_wheels(&assembly, ship)?;
        }
    }
    Ok(())
}

fn check_wheels(assembly: &Assembly, ship: &str) -> Result<(), Box<dyn Error>> {
    let mut front = 0;
    let mut back = 0;
    let gears = assembly
        .parts()
        .iter()
        .filter(|part| part.is_landing_gear());
    for part in gears {
        let model = part.model().ok_or("landing gear")?;
        let [lod] = model.lods.as_slice() else {
            return Err("gear level".into());
        };
        if lod.meshes.is_empty() {
            continue;
        }
        let library = part.materials().library().ok_or("gear materials")?;
        for mesh in &lod.meshes {
            let name = &model.nodes.get(mesh.node).ok_or("gear node")?.name;
            let mut roles = BTreeSet::new();
            for sub in &mesh.submeshes {
                let role = &library
                    .material(sub.material_id)
                    .ok_or("wheel material")?
                    .name;
                roles.insert(role.as_str());
            }
            match name.as_str() {
                "AEGS_Avenger_LandingGear_Front" => front += 1,
                "AEGS_Avenger_LandingGear_Back" => back += 1,
                _ => return Err(format!("unexpected gear {name}").into()),
            }
            assert_eq!(mesh.origin().ok_or("gear source")?.lod, 2, "{ship} {name}");
            assert_eq!(
                roles,
                [
                    "Black_Panels",
                    "aluminium",
                    "pipes_cables",
                    "powderpaint_dark"
                ]
                .into(),
                "{ship} {name}"
            );
        }
        assert_eq!(lod.level, 2, "{ship}");
        assert!(
            part.model_archive_sources()
                .iter()
                .any(|source| source.file() == ModelFile::LodGeometry(2)
                    && source.origin().is_some()
                    && source.supplies(model)),
            "{ship}"
        );
    }
    assert_eq!((front, back), (1, 2), "{ship}");
    Ok(())
}

#[test]
fn wheel_finishes_require_the_panel_and_three_visible_materials() -> Result<(), Box<dyn Error>> {
    let ranges = (0_u16..4)
        .map(|id| TestSubmesh {
            material_id: id,
            node: 1,
            first_index: u32::from(id) * 6,
            index_count: 6,
            first_vertex: u32::from(id) * 4,
            vertex_count: 4,
        })
        .collect();
    let fixture = TestModel::cube().with_submeshes(ranges).single_file();
    let chunks = ChunkFile::parse(fixture.cgf())?;
    let mut companions =
        |_: CompanionPath<'_>| -> Result<Option<Vec<u8>>, CompanionError> { Ok(None) };
    let model = Model::read("wheel.cgf", &chunks, &mut companions)?;
    let mesh = model
        .lods
        .first()
        .and_then(|lod| lod.meshes.first())
        .ok_or("wheel")?;
    let mut library = MaterialLibrary::parse(
        "wheel.mtl",
        br#"<Material><SubMaterials>
        <Material Name="Black_Panels" Shader="HardSurface"/>
        <Material Name="pipes_cables" Shader="Illum"/>
        <Material Name="aluminium" Shader="Illum"/>
        <Material Name="powderpaint_dark" Shader="HardSurface"/>
        </SubMaterials></Material>"#,
    )?;
    assert!(super::wheel_finishes(&library, 0, mesh));
    assert!(
        !super::wheel_finishes(&library, 1, mesh),
        "cable-only material"
    );
    library.materials.last_mut().ok_or("paint")?.opacity = 0.0;
    assert!(!super::wheel_finishes(&library, 0, mesh), "invisible paint");
    library.materials.pop();
    assert!(!super::wheel_finishes(&library, 0, mesh), "missing paint");
    Ok(())
}
