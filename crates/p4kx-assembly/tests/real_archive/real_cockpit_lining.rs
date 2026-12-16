// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checks the cockpit lining behind the simplified 85X canopy.

use std::error::Error;

use p4kx_assembly::{
    ArchiveFiles, ArchiveModels, Assembly, AssemblyOptions, Attachment, LoadoutChanges,
    LoadoutResolver, ModelProvider,
};
use p4kx_extraction::{Archive, DataForgeEntry};
use p4kx_model::Model;
use p4kx_testkit::{real_archive_key, real_archive_path};

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn canopy_keeps_its_glass_and_gets_only_the_missing_lining() -> Result<(), Box<dyn Error>> {
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let files = ArchiveFiles::new(&archive);
    let mut resolver = LoadoutResolver::new(&forge).with_files(&files);
    let models = ArchiveModels::new(&archive);
    let record = resolver.entities().find("ORIG_85X")?;
    let mut changes = LoadoutChanges::new();
    for port in resolver.resolve(&record)?.ports() {
        if !matches!(port.attachment(), Attachment::Empty)
            && !port.name().eq_ignore_ascii_case("hardpoint_paint")
        {
            changes.set_excluded(port.name())?;
        }
    }
    let tree = resolver.resolve_with(&record, &changes)?;
    let options = AssemblyOptions::default().with_lod(3);
    let assembly = Assembly::build(&tree, &models, &options)?;
    let root = assembly.root().ok_or("hull")?;
    let geometry = root.geometry().ok_or("geometry")?;
    let coarse = models.model(geometry, 3)?;
    let fine = models.model(geometry, 2)?;
    check_lining(&assembly, &coarse.model, &fine.model)?;

    let vertices: usize = assembly
        .parts()
        .iter()
        .filter_map(|part| part.model()?.lods.first())
        .map(p4kx_model::Lod::vertex_count)
        .sum();
    let limited = options.with_limits(usize::MAX, vertices.checked_sub(1).ok_or("no vertices")?);
    let partial = Assembly::build(&tree, &models, &limited)?;
    let model = partial
        .root()
        .and_then(|part| part.model())
        .ok_or("limited hull")?;
    assert!(
        model.lods == coarse.model.lods,
        "the lining must fit in full"
    );
    Ok(())
}

fn check_lining(assembly: &Assembly, coarse: &Model, fine: &Model) -> Result<(), Box<dyn Error>> {
    let root = assembly.root().ok_or("hull")?;
    let model = root.model().ok_or("model")?;
    let lod = model.lods.first().ok_or("assembly level")?;
    let raw = coarse.lods.first().ok_or("source level")?;
    let source = fine.lods.first().ok_or("lining level")?;
    let node = model
        .nodes
        .iter()
        .position(|node| node.name == "Body_internals")
        .ok_or("lining")?;
    assert!(
        model.nodes == coarse.nodes,
        "keep all original node transforms"
    );
    assert_eq!(lod.level, 3, "retain the requested level");
    assert!(
        !raw.meshes.iter().any(|mesh| mesh.node == node),
        "the source already has a lining"
    );
    assert_eq!(
        lod.meshes.len(),
        raw.meshes.len() + 1,
        "add exactly one lining"
    );
    assert!(
        lod.meshes.is_sorted_by_key(|mesh| mesh.node),
        "keep node order"
    );
    assert!(
        lod.meshes
            .iter()
            .filter(|mesh| mesh.node != node)
            .eq(&raw.meshes),
        "retain every other mesh including the canopy"
    );
    let lining = source
        .meshes
        .iter()
        .find(|mesh| mesh.node == node)
        .ok_or("original")?;
    assert!(
        lod.meshes.contains(lining),
        "keep the original panel and trim"
    );
    let origin = lining.origin().ok_or("lining source")?;
    assert_eq!(origin.lod, 2, "use the neighbouring level");
    assert!(
        model.chunks.iter().any(|chunk| origin.matches_chunk(chunk)),
        "keep the original chunk"
    );
    let sources = root.model_archive_sources().iter().filter(|source| {
        source.file() == origin.file && source.origin().is_some() && source.supplies(model)
    });
    assert_eq!(sources.count(), 1, "retain exactly one backing file");
    Ok(())
}
