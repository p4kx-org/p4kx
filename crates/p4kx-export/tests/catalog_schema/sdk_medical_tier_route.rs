// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};
use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::medical::{
    MedicalItemTierSnapshot, with_medical_item_tier_configs,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
};
use p4kx_export::{CatalogError, CatalogOptions};
use p4kx_extraction::{
    Archive, CancelToken, DataForgeEntry, FieldOrigin, InputScope, Language, SourceLocation,
    SourceUseRole,
};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestRecord, TestStruct, TestType, TestValue,
};

use super::super::MEDICAL_ITEM_TIER_CONFIGS;
use super::component_parity::marker_rows;
use super::{Route, TestResult, facility_medbed_fixture as fixture};

const FAMILY: &str = "MedicalItemTierConfig";
const CONFIG_RECORD: u32 = 1;

#[derive(Clone, Copy)]
enum SourceStorage {
    Plain,
    Encrypted,
}

pub(super) fn read() -> TestResult<Route> {
    let (_directory, archive) = open(&fixture::database(), SourceStorage::Encrypted)?;
    let entry = DataForgeEntry::read(&archive)?;
    let catalog = FixtureCatalogs::build(&archive, &entry, CatalogOptions::new(UNIX_EPOCH))?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    session.with_medical_item_tier_configs(CatalogRecordSelection::All, None, |snapshot| {
        session
            .parsed(None)?
            .values_only()
            .with_medical_item_tier_configs(CatalogRecordSelection::All, None, |values| {
                super::record_values::records(
                    &snapshot.rows,
                    snapshot.availability,
                    &snapshot.coverage,
                    &values,
                )
            })??;
        verify_catalog(&snapshot, &catalog)?;
        Route::queried_rows(MEDICAL_ITEM_TIER_CONFIGS, &snapshot.rows, None)
    })?
}

fn verify_catalog(snapshot: &MedicalItemTierSnapshot<'_>, catalog: &FixtureCatalogs) -> TestResult {
    assert_marker_inventory(&snapshot.source_inventory);
    marker_rows(
        MEDICAL_ITEM_TIER_CONFIGS,
        snapshot.availability,
        &snapshot.rows,
        catalog,
    )?;
    assert_eq!(
        positions(snapshot)?,
        [CONFIG_RECORD],
        "the physical standalone definition was selected"
    );
    let [row] = snapshot.rows.as_slice() else {
        return Err("one original medical tier definition".into());
    };
    let consumption = row
        .resource_consumption()
        .value()
        .ok_or("authored resource consumption")?;
    assert_eq!(
        consumption
            .bed_resource()
            .value()
            .and_then(|reference| reference.resolved_index()),
        Some(2),
        "the original ResourceType reference retains the target Record index"
    );
    let tiers = row
        .med_bed_configs()
        .value()
        .ok_or("authored med-bed tiers")?;
    let [first, second, third] = tiers.as_slice() else {
        return Err("three authored med-bed tiers".into());
    };
    for (tier, label, range) in [
        (first, "FixtureTierTwo", 0),
        (second, "FixtureTierOne", 73_001),
        (third, "FixtureTierTwo", 0),
    ] {
        let tier = tier.value().ok_or("present tier declaration")?;
        assert_eq!(
            tier.tier().value(),
            Some(&label),
            "original tier label and array order"
        );
        assert_eq!(
            tier.default_respawn_range().value(),
            Some(&range),
            "original respawn range"
        );
    }
    verify_origin(catalog, consumption.surgery_t1().origin())
}

fn verify_origin(catalog: &FixtureCatalogs, origin: &FieldOrigin) -> TestResult {
    assert_eq!(
        origin.contains_encrypted_source(),
        Some(true),
        "the capacity is sourced from encrypted DataForge"
    );
    assert!(
        origin.source_set_complete(),
        "the original capacity evidence is complete"
    );
    let path = format!(
        "{MEDICAL_ITEM_TIER_CONFIGS}/rows/0/resourceConsumption/value/resourceAmountForSurgeryT1"
    );
    assert!(
        origin.source_uses_refs().is_empty(),
        "the SDK retains the capacity marker"
    );
    assert!(
        catalog.contributors(&path)?.iter().any(|used| {
            used.scope() == InputScope::Payload
                && matches!(used.role(), SourceUseRole::Payload | SourceUseRole::Selector)
                && matches!(used.location(), SourceLocation::Subresource { namespace, indices, .. }
                    if namespace == "dataforgeValue" && indices.first() == Some(&u64::from(CONFIG_RECORD)))
        }),
        "the Full Catalog retains the original medical capacity operand"
    );
    Ok(())
}

#[test]
fn medical_sdk_preserves_physical_aliases_without_reading_locales() -> TestResult {
    let database = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(FAMILY))
        .structure(TestStruct::new("OtherMedicalFixture"))
        .record(TestRecord::new(
            7,
            FAMILY,
            "Fixture.Tier",
            "fixture/tier.xml",
        ))
        .record(TestRecord::new(
            7,
            FAMILY,
            "Fixture.Alias",
            "fixture/alias.xml",
        ))
        .record(TestRecord::new(
            7,
            "OtherMedicalFixture",
            "Fixture.Other",
            "fixture/other.xml",
        ));
    let (_folder, archive) = open(&database, SourceStorage::Plain)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let guid = forge.record(0).ok_or("original fixture identity")?.guid();
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    for (selection, expected) in [
        (CatalogRecordSelection::Guid(guid), [0, 1].as_slice()),
        (CatalogRecordSelection::RecordIndex(1), [1].as_slice()),
        (CatalogRecordSelection::RecordIndex(2), [].as_slice()),
    ] {
        parsed.with_medical_item_tier_configs(selection, None, |snapshot| {
            assert_eq!(
                positions(&snapshot)?,
                expected,
                "selection preserves every admitted physical alias"
            );
            assert!(
                matches!(snapshot.availability, DatasetAvailability::Available),
                "declared family is available independently of the selection"
            );
            Ok::<_, Box<dyn std::error::Error>>(())
        })??;
    }
    assert_eq!(
        archive.key_demand().snapshot().unread(),
        0,
        "the encrypted locale was not attempted"
    );
    Ok(())
}

#[test]
fn medical_sdk_surfaces_incomplete_fields_and_cancellation() -> TestResult {
    let database = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(FAMILY).field("medBedConfigs", TestType::Int32))
        .record(
            TestRecord::new(1, FAMILY, "Fixture.Invalid", "fixture/invalid.xml")
                .value("medBedConfigs", TestValue::Int32(12)),
        );
    let (_folder, archive) = open(&database, SourceStorage::Plain)?;
    with_medical_item_tier_configs(&archive, CatalogRecordSelection::All, None, |snapshot| {
        let [row] = snapshot.rows.as_slice() else {
            return Err("one readable but incomplete medical definition".into());
        };
        assert_eq!(
            snapshot.coverage.incomplete_fields,
            [0],
            "affected original Record is explicit"
        );
        assert!(
            row.med_bed_configs().value().is_none(),
            "a scalar cannot stand for a tier array"
        );
        assert!(
            !row.additional_fields().roots().is_empty(),
            "the incompatible source remains authored"
        );
        Ok::<_, Box<dyn std::error::Error>>(())
    })??;
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(
        matches!(
            with_medical_item_tier_configs(
                &archive,
                CatalogRecordSelection::All,
                Some(&cancel),
                |_| ()
            ),
            Err(CatalogError::Cancelled)
        ),
        "a cancelled query yields no snapshot"
    );
    Ok(())
}

fn positions(snapshot: &MedicalItemTierSnapshot<'_>) -> TestResult<Vec<u32>> {
    snapshot
        .rows
        .iter()
        .map(|row| {
            row.source()
                .record_index()
                .value()
                .copied()
                .ok_or_else(|| "physical medical Record".into())
        })
        .collect()
}

fn open(
    database: &DataForgeBuilder,
    storage: SourceStorage,
) -> TestResult<(tempfile::TempDir, Archive)> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("medical-fixture.p4k");
    let dataforge = TestEntry::stored("Data/Game2.dcb", database.build());
    let (dataforge, key, english) = match storage {
        SourceStorage::Plain => (
            dataforge,
            None,
            TestEntry::stored(Language::English.global_ini_path(), b"shared=Fixture\n").encrypted(),
        ),
        SourceStorage::Encrypted => (
            dataforge.encrypted(),
            Some(p4kx_testkit::test_key()),
            TestEntry::stored(Language::English.global_ini_path(), b"shared=Fixture\n"),
        ),
    };
    ArchiveBuilder::new()
        .entry(dataforge)
        .entry(english)
        .write_to(&path)?;
    Ok((folder, Archive::open_with_key(path, key)?))
}
