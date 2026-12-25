// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::fixture::{self, Fault, TestResult};
use crate::catalog_queries::ship_source_values::ShipSourceValue;
use crate::catalog_queries::{
    ArchiveValuesOnly, CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::resource_number::ResourceNumber;
use crate::{CatalogError, MassBasis, ShipBaseOptions};
use p4kx_extraction::{
    Archive, CancelToken, EvidenceMode, EvidenceStatus, Language, SourceValueState,
};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestInstance, TestStruct, TestType,
    TestValue, entity_schema,
};
use std::error::Error;
use std::path::Path;
use std::time::UNIX_EPOCH;

#[test]
fn source_values_preserve_aliases_and_insurance_without_leaking_into_checked_queries() -> TestResult
{
    let folder = tempfile::tempdir()?;
    let archive = open(folder.path(), Fault::None)?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    parsed.values_only().with_ship_sources_and_store_slugs(
        None,
        |snapshot, _, _| -> TestResult {
            assert!(
                matches!(snapshot.evidence, EvidenceStatus::Unassessed),
                "snapshot status"
            );
            assert!(snapshot.failed_roots.is_empty(), "resolved fixtures");
            let [first, alias] = snapshot.rows.as_slice() else {
                return Err("both Ships".into());
            };
            assert_eq!(
                first.source.guid().value(),
                alias.source.guid().value(),
                "nominal aliases"
            );
            assert_eq!(
                first.source.record_index().value(),
                Some(&0),
                "first physical Ship"
            );
            assert_eq!(
                alias.source.record_index().value(),
                Some(&1),
                "second physical Ship"
            );
            check_insurance(first)?;
            let id = first.name.value().ok_or("shared name")?.as_str();
            assert_eq!(
                alias.name.value().ok_or("alias name")?.as_str(),
                id,
                "shared reference"
            );
            let matches = snapshot
                .public_names
                .iter()
                .filter(|name| name.id().value().is_some_and(|key| key.as_str() == id));
            assert_eq!(matches.count(), 1, "one entry per shared name");
            Ok(())
        },
    )??;
    parsed.with_ship_sources(CatalogRecordSelection::RecordIndex(0), None, |snapshot| {
        assert_eq!(
            snapshot.rows()[0].insurance().origin().evidence_mode(),
            EvidenceMode::Checked,
            "per-call evidence"
        );
    })?;
    Ok(())
}

fn check_insurance(first: &ShipSourceValue<'_>) -> TestResult {
    assert!(
        matches!(first.evidence, EvidenceStatus::Unassessed),
        "Ship status"
    );
    assert_eq!(
        first.source.guid().origin().evidence_mode(),
        EvidenceMode::ValuesOnly,
        "unassessed identity"
    );
    assert_eq!(
        first.insurance.origin().evidence_mode(),
        EvidenceMode::ValuesOnly,
        "unassessed insurance"
    );
    let insurance = first.insurance.value().ok_or("first insurance")?;
    assert_eq!(
        insurance.restore_on_claim().value(),
        Some(&false),
        "first declaration wins"
    );
    let params = insurance.params().value().ok_or("insurance parameters")?;
    let Some(ResourceNumber::UInt64 { value }) = params.expedite_fee().value() else {
        return Err("exact fee".into());
    };
    assert_eq!(value.get(), u64::MAX, "full precision");
    assert_eq!(
        params.expedite_fee().origin().evidence_mode(),
        EvidenceMode::ValuesOnly,
        "unassessed nested fields"
    );

    Ok(())
}

#[test]
fn source_values_preserve_null_and_unreadable_insurance_parameters() -> TestResult {
    for (fault, expected) in [
        (Fault::NullParams, SourceValueState::Null),
        (Fault::UnreadableParams, SourceValueState::Unreadable),
    ] {
        let folder = tempfile::tempdir()?;
        let archive = open(folder.path(), fault)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        parsed.values_only().with_ship_sources(
            CatalogRecordSelection::RecordIndex(0),
            None,
            |snapshot| -> TestResult {
                let [first] = snapshot.rows.as_slice() else {
                    return Err("physical selection".into());
                };
                let insurance = first.insurance.value().ok_or("first insurance")?;
                assert_eq!(
                    insurance.params().state(),
                    expected,
                    "preserve the first declaration's state"
                );
                Ok(())
            },
        )??;
    }
    Ok(())
}

#[test]
fn source_values_check_cancellation_before_and_after_the_callback() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = open(folder.path(), Fault::None)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let cancel = CancelToken::new();
    let result = parsed.values_only().with_ship_sources(
        CatalogRecordSelection::RecordIndex(u32::MAX),
        Some(&cancel),
        |snapshot| {
            assert!(snapshot.rows.is_empty(), "no matching Ship");
            cancel.cancel();
        },
    );
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "cancellation after callback"
    );
    let mut called = false;
    let result = parsed
        .values_only()
        .with_ship_sources_and_store_slugs(Some(&cancel), |_, _, _| called = true);
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "cancellation before mapping"
    );
    assert!(!called, "pre-cancelled callback");
    Ok(())
}

fn open(folder: &Path, fault: Fault) -> Result<Archive, Box<dyn Error>> {
    let path = folder.join("ships.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            "Data/Game2.dcb",
            fixture::database(fault).build(),
        ))
        .entry(TestEntry::stored(
            Language::English.global_ini_path(),
            b"ship_name=Freighter\n",
        ))
        .write_to(&path)?;
    Ok(Archive::open(path)?)
}

#[test]
fn physics_fallback_checks_the_declared_family() -> TestResult {
    let foreign = TestInstance::new("Unrelated").value("Mass", TestValue::Single(300.0));
    let physics = TestInstance::new("SEntityPhysicsControllerParams")
        .value("PhysType", TestValue::Struct(foreign));
    let database = entity_schema(DataForgeBuilder::new())
        .structure(TestStruct::new("Unrelated").field("Mass", TestType::Single))
        .record(
            TestEntity::new(
                1,
                "Valid",
                "libs/foundry/records/entities/spaceships/valid.xml",
            )
            .physics_mass(25.0)
            .record(),
        )
        .record(
            TestEntity::new(
                2,
                "Foreign",
                "libs/foundry/records/entities/spaceships/foreign.xml",
            )
            .component(TestValue::Struct(physics))
            .record(),
        );
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("physics.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    check_base_physics(&archive)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    parsed.values_only().with_ship_sources(
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            let [valid, foreign] = snapshot.rows.as_slice() else {
                return Err("two physics rows".into());
            };
            let mass = valid.mass.ok_or("physics fallback")?;
            assert_eq!(mass.kg.to_bits(), 25.0_f64.to_bits(), "valid mass");
            assert_eq!(mass.basis, MassBasis::Physics, "basis");
            assert!(foreign.mass.is_none(), "unrelated pointer");
            Ok(())
        },
    )??;
    Ok(())
}

fn check_base_physics(archive: &Archive) -> TestResult {
    let options = ShipBaseOptions::new(UNIX_EPOCH);
    let values = ArchiveValuesOnly::new(archive).read_ship_base(&options)?;
    let checked = crate::build_ship_base(archive, &options)?;
    let [valid, foreign] = values.rows.as_slice() else {
        return Err("both physical owners".into());
    };
    let mass = valid.base.mass.as_ref().ok_or("derived physics fallback")?;
    assert_eq!(
        mass.kg.to_bits(),
        25.0_f64.to_bits(),
        "valid derived pointer"
    );
    assert!(
        foreign.base.mass.is_none(),
        "unrelated PhysType cannot supply mass"
    );
    let actual = values.rows.iter().map(|row| &row.base);
    assert!(actual.eq(checked.ships()), "checked base parity");
    Ok(())
}

#[test]
fn failed_patch_does_not_publish_stale_vehicle_tags() -> TestResult {
    for failed in [false, true] {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("tags.p4k");
        let base = "Scripts/Entities/Vehicles/Implementations/Xml/scope.xml";
        let patch_file =
            "Scripts/Entities/Vehicles/Implementations/Xml/Modifications/scope_Observed.xml";
        let xml=br#"<Vehicle itemPortTags="ship" requiredItemTags="fighter">
            <Modifications><Modification name="Observed" patchFile="Modifications/scope_Observed.xml"/></Modifications>
        </Vehicle>"#;
        let database = entity_schema(DataForgeBuilder::new()).record(
            TestEntity::new(
                1,
                "ScopeFixture",
                "libs/foundry/records/entities/spaceships/scope.xml",
            )
            .vehicle(base, "Observed")
            .record(),
        );
        let mut builder = ArchiveBuilder::new()
            .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
            .entry(TestEntry::stored(format!("Data/{base}"), xml.as_slice()));
        if failed {
            builder = builder.entry(TestEntry::stored(
                format!("Data/{patch_file}"),
                b"<Patch><Part".as_slice(),
            ));
        }
        builder.write_to(&path)?;
        let archive = Archive::open(path)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let all = CatalogRecordSelection::All;
        let (ports, required) = parsed
            .values_only()
            .with_ship_sources(all, None, |snapshot| {
                snapshot
                    .rows
                    .into_iter()
                    .next()
                    .map(|row| (row.item_port_tags, row.required_item_tags))
            })?
            .ok_or("tag row")?;
        assert_eq!(ports.is_none(), failed, "suppressed failed patch");
        parsed.with_ship_sources(all, None, |snapshot| {
            let checked = &snapshot.rows()[0];
            assert_eq!(
                ports.as_ref(),
                checked.item_port_tags().value(),
                "port tags"
            );
            assert_eq!(
                required.as_ref(),
                checked.required_item_tags().value(),
                "required tags"
            );
        })?;
    }
    Ok(())
}
