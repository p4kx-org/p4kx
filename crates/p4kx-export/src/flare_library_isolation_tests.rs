// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_extraction::{
    DataForgeError, FieldOrigin, InputScope, PhysicalSourceKind, SourceInventory, SourceUseRole,
};

use super::{DATAFORGE, NEW, TestResult, field, fixture_with_dataforge, node};
use crate::catalog_queries::ProvenanceMode;
use crate::catalog_queries::flares::{
    FlareLibrarySelection, FlareValue, read_flare_libraries_with_provenance_mode,
};
use crate::catalog_table::DatasetAvailability;
use crate::{CatalogError, CatalogOptions, build_catalog};

#[test]
fn targeted_full_flare_ignores_truncated_dataforge() -> TestResult {
    let (_folder, archive) = fixture_with_dataforge(vec![0])?;
    let snapshot = read_flare_libraries_with_provenance_mode(
        &archive,
        FlareLibrarySelection::ArchivePath(NEW),
        ProvenanceMode::Full,
        None,
    )?;
    assert!(
        matches!(snapshot.availability, DatasetAvailability::Available),
        "the selected encrypted Flare library remains available"
    );
    let [library] = snapshot.rows.as_slice() else {
        return Err("the exact Flare path must return one physical library".into());
    };
    let brightness = field(node(library.elements(), "Common")?, "Brightness")?.value();
    assert_eq!(
        brightness.value(),
        Some(&FlareValue::Number(4.125)),
        "the targeted route decodes the authored value"
    );
    assert_flare_origin(&snapshot.source_inventory, brightness.origin())?;

    assert!(
        matches!(
            build_catalog(
                &archive,
                CatalogOptions::new(UNIX_EPOCH).with_full_provenance()
            ),
            Err(CatalogError::DataForge(DataForgeError::Truncated {
                part: "header",
                ..
            }))
        ),
        "the same archive fails full catalog construction at the truncated DataForge header"
    );
    Ok(())
}

fn assert_flare_origin(inventory: &SourceInventory, origin: &FieldOrigin) -> TestResult {
    assert!(
        origin.source_set_complete(),
        "the Flare value has complete evidence"
    );
    assert_eq!(
        origin.contains_encrypted_source(),
        Some(true),
        "the Flare payload is encrypted"
    );

    let mut flare_source = None;
    for source in inventory.sources() {
        if let PhysicalSourceKind::ArchiveEntry(entry) = source.kind() {
            let path = entry.path().value().map(String::as_str);
            assert_ne!(
                path,
                Some(DATAFORGE),
                "the unrelated database has no scoped source"
            );
            if path == Some(NEW) {
                flare_source = Some(source.id());
            }
        }
    }
    let source = flare_source.ok_or("the original Flare Entry is retained")?;
    assert!(
        inventory.uses().iter().any(|usage| {
            usage.source() == source
                && usage.scope() == InputScope::Payload
                && usage.role() == SourceUseRole::Payload
                && origin.source_uses_refs().contains(usage.id())
        }),
        "the value references a physical Flare payload use"
    );

    Ok(())
}
