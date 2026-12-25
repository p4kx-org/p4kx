// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::path::Path;

use p4kx_extraction::Archive;
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry};

use super::{Sources, variants};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};

const DEFINITION: &str = "Scripts/Entities/Vehicles/Implementations/Xml/Shared.xml";
const UNRELATED: &str = "Scripts/Entities/Vehicles/Implementations/Xml/Other.xml";

fn fixture(path: &Path) -> Result<Archive, Box<dyn Error>> {
    let mut database = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8));
    for (guid, class, definition) in [
        (1, "Selected", DEFINITION),
        (2, "Base", DEFINITION),
        (3, "Unrelated", UNRELATED),
    ] {
        let path = format!("libs/foundry/records/entities/spaceships/{class}.xml");
        let entity = TestEntity::new(guid, class, path)
            .attach_type("NOITEM_Vehicle")
            .vehicle(definition, "");
        database = database.record(entity.record());
    }
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .entry(TestEntry::stored(
            format!("Data/{DEFINITION}"),
            b"<Vehicle/>",
        ))
        .write_to(path)?;
    Ok(Archive::open(path)?)
}

#[test]
fn values_never_retain_selected_or_unselected_header_receipts() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let archive = fixture(&dir.path().join("Data.p4k"))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let base =
        parsed.project_ship_query(CatalogRecordSelection::RecordIndex(0), None, |query| {
            query.run_values::<Sources, _>(
                |snapshot| {
                    assert_eq!(snapshot.rows.len(), 1, "one selected Ship");
                    let target = snapshot.rows.first()?.variant_of()?.value()?;
                    target.target_record_index().value().copied()
                },
                |query, input, rows| {
                    let origins = input.origins();
                    let before = origins.uses.registered_use_count()?;
                    variants::project_values(query.archive, input, rows, query.cancel)?;
                    assert_eq!(
                        origins.uses.registered_use_count()?,
                        before,
                        "no optional variant uses"
                    );
                    for record in input.forge().records() {
                        let path = record
                            .record_path()
                            .map_err(crate::CatalogError::DataForge)?;
                        assert!(
                            !origins.health_texts().contains_text_for_test(path)?,
                            "no receipt for {path}"
                        );
                    }
                    Ok(())
                },
            )
        })?;
    assert_eq!(
        base,
        Some(1),
        "the unselected Ship supplied the physical base"
    );
    Ok(())
}
