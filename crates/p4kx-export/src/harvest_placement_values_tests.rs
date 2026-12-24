// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, EvidenceStatus, SourceEncryption};
use p4kx_testkit::{TestEntry, TestRecord};

use super::{CONFIG, TARGET, TYPE, TestResult};
use crate::CatalogError;
use crate::catalog_queries::loot::{HarvestPlacementLink, HarvestPlacementValues};
use crate::catalog_queries::{AssetReadError, CatalogLanguageSelection, CatalogQuerySession};

const NO_LANGUAGES: CatalogLanguageSelection<'_> = CatalogLanguageSelection::Selected(&[]);

#[test]
fn harvest_values_keep_nested_members_duplicate_records_and_unresolved_rows() -> TestResult {
    let container = super::container().entry(TestEntry::stored(
        "entdata/a.entxml",
        super::entity(TARGET, CONFIG),
    ));
    let database = super::database(TYPE).record(TestRecord::new(
        1,
        TYPE,
        "second",
        "libs/foundry/records/second.xml",
    ));
    let (_folder, archive) = super::archive(&super::fixture(&container, &database))?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only().read_harvest_placements(0, None)?;
    let checked = parsed.read_harvest_placements(0, None)?;
    assert_eq!(values.entry_index, checked.entry_index, "outer Entry");
    assert_eq!(
        values.descriptor_index, checked.descriptor_index,
        "descriptor"
    );
    assert_eq!(
        checked.descriptor_encryption,
        SourceEncryption::Unencrypted,
        "request-local markers"
    );
    let [resolved, missing] = values.placements.as_slice() else {
        return Err("two physical declarations".into());
    };
    assert_eq!(resolved.entity_indices, [1], "physical owner");
    assert_eq!(
        resolved.link,
        HarvestPlacementLink::AmbiguousConfig,
        "duplicate GUID"
    );
    assert_eq!(
        missing.link,
        HarvestPlacementLink::MissingEntity,
        "missing owner"
    );
    let entity = values.entities.get(&1).ok_or("physical EntXML")?;
    let [config] = entity.configs.as_slice() else {
        return Err("one selector".into());
    };
    let records: Vec<_> = config
        .records
        .iter()
        .map(|record| record.record_index)
        .collect();
    assert_eq!(records, [0, 1], "physical order");
    assert!(
        matches!(
            resolved.entity_indices_encryption,
            EvidenceStatus::Unassessed
        ),
        "owner lookup"
    );
    check_serialized_evidence(&values)
}

fn check_serialized_evidence(values: &HarvestPlacementValues) -> TestResult {
    let serialized = serde_json::to_value(values)?;
    for path in [
        "/evidence",
        "/placements/0/evidence",
        "/placements/1/evidence",
        "/entities/1/evidence",
        "/entities/1/configs/0/evidence",
    ] {
        assert_eq!(
            serialized.pointer(path).and_then(serde_json::Value::as_str),
            Some("unassessed"),
            "status at {path}"
        );
    }
    Ok(())
}

#[test]
fn harvest_values_reject_wrong_entries_malformed_members_and_cancellation() -> TestResult {
    let broken = super::container().entry(TestEntry::stored("entdata/broken.entxml", "<Entity>"));
    let (_folder, archive) = super::archive(&super::fixture(&broken, &super::database(TYPE)))?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    assert!(
        matches!(
            values.read_harvest_placements(2, None),
            Err(AssetReadError::Path(_))
        ),
        "wrong family"
    );
    assert!(
        matches!(
            values.read_harvest_placements(0, None),
            Err(AssetReadError::Xml { .. })
        ),
        "malformed XML"
    );
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(
        matches!(
            values.read_harvest_placements(0, Some(&cancel)),
            Err(AssetReadError::Catalog(CatalogError::Cancelled))
        ),
        "cancellation before XML"
    );
    Ok(())
}
