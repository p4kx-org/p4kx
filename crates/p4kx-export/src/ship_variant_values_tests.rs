// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_extraction::{Archive, EvidenceMode, SourceValueState, SourcedValue};
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntry};

use super::fixture::{self, Fault, TestResult};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::catalog_read::original::OriginalValueFact;

fn open(
    folder: &Path,
    database: &DataForgeBuilder,
    vehicle: &str,
) -> Result<Archive, Box<dyn std::error::Error>> {
    let path = folder.join("Data.p4k");
    let xml = format!("Data/Scripts/Entities/Vehicles/Implementations/Xml/{vehicle}.xml");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .entry(TestEntry::stored(xml, b"<Vehicle/>").encrypted())
        .write_to(&path)?;
    Ok(Archive::open_with_key(
        path,
        Some(p4kx_testkit::test_key()),
    )?)
}

#[test]
fn player_base_wins_without_optional_field_observations() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = open(folder.path(), &fixture::variant_candidates(), "Match")?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let selected = CatalogRecordSelection::RecordIndex(0);
    let before = OriginalValueFact::observation_count();
    values.with_ship_sources(selected, None, |sources| {
        assert!(
            sources.rows.iter().all(|row| row.variant_of().is_none()),
            "source-only query"
        );
    })?;
    let after_sources = OriginalValueFact::observation_count();
    values.with_ships(selected, None, |snapshot| -> TestResult {
        let [row] = snapshot.rows.as_slice() else {
            return Err("one selected Ship".into());
        };
        let decision = row.variant_of().ok_or("canonical decision")?;
        let base = decision.value().ok_or("unselected player Ship")?;
        assert_eq!(
            base.target_record_index().value(),
            Some(&fixture::VARIANT_BASE_INDEX),
            "player outranks earlier class"
        );
        assert_eq!(
            base.guid().origin().evidence_mode(),
            EvidenceMode::ValuesOnly,
            "unassessed base"
        );
        Ok(())
    })??;
    assert_eq!(
        OriginalValueFact::observation_count() - after_sources,
        after_sources - before,
        "the variant survey adds no optional field observations"
    );
    parsed.with_ships(selected, None, |snapshot| -> TestResult {
        let [row] = snapshot.rows() else {
            return Err("one checked Ship".into());
        };
        let decision = row.variant_of().ok_or("checked decision")?;
        assert_eq!(
            decision.origin().contains_encrypted_source(),
            Some(true),
            "verified vehicle payload"
        );
        let target = decision.value().ok_or("checked base")?;
        assert_eq!(
            target.target_record_index().value(),
            Some(&fixture::VARIANT_BASE_INDEX),
            "same physical winner"
        );
        Ok(())
    })??;
    Ok(())
}

#[test]
fn unreadable_component_prefix_or_linked_manifest_prevents_a_rank() -> TestResult {
    for fault in [Fault::EarlierComponent, Fault::None] {
        let folder = tempfile::tempdir()?;
        let archive = open(folder.path(), &fixture::database(fault), "Original")?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let selected = CatalogRecordSelection::RecordIndex(0);
        let checked = parsed.with_ships(selected, None, |snapshot| {
            snapshot
                .rows()
                .first()?
                .variant_of()
                .map(SourcedValue::state)
        })?;
        let value = parsed
            .values_only()
            .with_ships(selected, None, |snapshot| {
                snapshot.rows.first()?.variant_of().map(SourcedValue::state)
            })?;
        assert_eq!(
            checked,
            Some(SourceValueState::Unreadable),
            "incomplete checked rank"
        );
        assert_eq!(value, checked, "unassessed rank retains actual failures");
    }
    Ok(())
}
