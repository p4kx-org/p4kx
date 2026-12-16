// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_testkit::{real_archive_key, real_archive_path};

use crate::{
    ArchiveFiles, ArchiveModels, Assembly, AssemblyOptions, LoadoutResolver, ModelProvider,
};

pub(super) fn hull(
    resolver: &mut LoadoutResolver<'_>,
    models: &ArchiveModels<'_>,
    ship: &str,
    lod: u32,
) -> Result<Assembly, Box<dyn Error>> {
    let record = resolver.entities().find(ship)?;
    let tree = resolver.resolve(&record)?;
    let mut changes = crate::LoadoutChanges::new();
    for port in tree.ports() {
        if !matches!(port.attachment(), crate::Attachment::Empty)
            && !port.name().eq_ignore_ascii_case("hardpoint_paint")
        {
            changes.set_excluded(port.name())?;
        }
    }
    let hull = resolver.resolve_with(&record, &changes)?;
    let assembly = Assembly::build(&hull, models, &AssemblyOptions::default().with_lod(lod))?;
    Ok(assembly)
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn engine_markers_keep_their_nodes_but_not_the_boxes() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    for ship in [
        "AEGS_Hammerhead_GS",
        "AEGS_Tiburon",
        "MISC_Prospector",
        "MISC_Prospector_BTALA",
        "MISC_Prospector_Collector_Indust",
    ] {
        for lod in 0..=3 {
            let assembly = hull(&mut resolver, &models, ship, lod)?;
            let root = assembly.root().ok_or("root")?;
            let source = models.model(root.geometry().ok_or("geometry")?, lod)?;
            let model = root.model().ok_or("model")?;
            assert_eq!(model.nodes, source.model.nodes);
            let meshes = &model.lods.first().ok_or("assembled shell")?.meshes;
            let source_meshes = &source.model.lods.first().ok_or("original")?.meshes;
            let mut retained = meshes.iter();
            let mut count = 0;
            for mesh in source_meshes {
                let name = &model.nodes.get(mesh.node).ok_or("node")?.name;
                if name.starts_with("dbr_engine_detach_main_")
                    || name.starts_with("dbr_MainThruster_")
                    || name.starts_with("dbr_RetroThruster_")
                {
                    assert_eq!(mesh.indices.len(), 36);
                    count += 1;
                } else {
                    assert!(retained.next() == Some(mesh), "{ship} LOD{lod} {name}");
                }
            }
            assert!(retained.next().is_none(), "{ship} LOD{lod}");
            let has_boxes = lod == 0 || (ship == "AEGS_Tiburon" && lod == 1);
            assert_eq!(count, if has_boxes { 4 } else { 0 }, "{ship} LOD{lod}");
        }
    }
    Ok(())
}
