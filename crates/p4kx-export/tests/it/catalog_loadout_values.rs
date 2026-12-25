// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::num::NonZeroUsize;
use std::thread;

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::equipment::{
    Loadout, LoadoutOwnerSelection, LoadoutValueOwner, LoadoutValueSummary,
};
use p4kx_export::catalog_queries::{
    CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, CancelToken, DataForgeEntry, EvidenceMode, EvidenceStatus};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestRecord, TestStruct, TestType,
    TestValue, entity_schema,
};

use super::{SelectedOwner, Stop, fixture, record_index, shared_guid_fixture, shared_xml_fixture};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::loadouts_fixture::{ALPHA, BROKEN, EMPTY_LOADOUT};
use crate::sdk_fixture_languages::NO_LANGUAGES;
use crate::sdk_marker_values;

const ALL: CatalogRecordSelection = CatalogRecordSelection::All;

#[test]
fn materialized_loadouts_preserve_nested_rows_and_unresolved_targets() -> TestResult {
    let (_folder, archive) = fixture()?;
    let entry = DataForgeEntry::read(&archive)?;
    let alpha = record_index(&entry, ALPHA)?;
    let session = CatalogQuerySession::from_entry(&archive, &entry, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    for selection in [ALL, CatalogRecordSelection::RecordIndex(alpha)] {
        let checked = parsed.read_loadouts(selection, None)?;
        let values = parsed.values_only().read_loadouts(selection, None)?;
        assert_eq!(values.summary.build, checked.build, "same Archive");
        assert_eq!(values.summary.row_count, checked.rows.len(), "emitted rows");
        assert_eq!(
            values.summary.selection.unreadable_headers, checked.coverage.unreadable_headers,
            "physical headers"
        );
        assert_eq!(
            values.summary.selection.unreadable_bodies, checked.coverage.unreadable_bodies,
            "physical bodies"
        );
        sdk_marker_values::check(&checked.rows, &values.rows)?;
        let ship = values
            .rows
            .iter()
            .find(|row| row.record_index() == alpha)
            .ok_or("Ship")?;
        let dock = ship
            .ports()
            .iter()
            .find(|port| port.docked_vehicle())
            .ok_or("docked vehicle")?;
        assert!(dock.ports().is_empty(), "docked vehicles remain unexpanded");
        assert_eq!(
            dock.docked_vehicle_origin().evidence_mode(),
            EvidenceMode::ValuesOnly,
            "docking is unassessed"
        );
        assert!(ship.port(&[0, 1]).is_some(), "nested mounted Item");
    }
    Ok(())
}

#[test]
fn ordered_loadout_visits_preserve_aliases_and_missing_indices() -> TestResult {
    let (_folder, archive, guid) = shared_guid_fixture()?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let requested = [2, u32::MAX, 0, 1, 2, u32::MAX, 10];
    let selection = LoadoutOwnerSelection::RecordIndices(&requested);
    let summary = compare_visits(&parsed, selection)?;
    assert_eq!(summary.owner_count, 3, "deduplicated physical selection");
    assert_eq!(summary.row_count, 3, "empty Ships have rows");
    assert_eq!(
        summary.missing_record_indices,
        [10, u32::MAX],
        "missing physical indices"
    );
    let selection = CatalogRecordSelection::Guid(guid);
    let checked = parsed.read_loadouts(selection, None)?;
    let values = parsed.values_only().read_loadouts(selection, None)?;
    sdk_marker_values::check(&checked.rows, &values.rows)?;
    let positions: Vec<_> = values.rows.iter().map(Loadout::record_index).collect();
    assert_eq!(positions, [0, 2], "alias tie order");
    Ok(())
}

fn compare_visits(
    parsed: &ParsedCatalogQueries<'_>,
    selection: LoadoutOwnerSelection<'_>,
) -> TestResult<LoadoutValueSummary> {
    let mut expected = Vec::new();
    let checked = parsed.visit_loadout_owners(selection, None, |owner| -> TestResult {
        expected.push(SelectedOwner {
            record_index: owner.record_index,
            entity_guid: owner.entity_guid,
            entity_kind: owner.entity_kind,
            row: owner.row.as_ref().map(serde_json::to_value).transpose()?,
        });
        Ok(())
    })?;
    let window = NonZeroUsize::new(2).ok_or("parallel window")?;
    let caller = thread::current().id();
    let values = parsed.values_only();
    let mut remaining = expected.iter().cycle();
    let mut count = 0;
    let mut visit = |owner: &LoadoutValueOwner| -> TestResult {
        assert_eq!(thread::current().id(), caller, "calling thread");
        count += 1;
        compare_owner(owner, remaining.next().ok_or("extra owner")?)
    };
    let serial = values.visit_loadout_owners(selection, None, &mut visit)?;
    let windowed = values.visit_loadout_owners_parallel(selection, window, None, &mut visit)?;
    let survey =
        values.visit_loadout_owners_with_parallel_survey(selection, window, None, visit)?;
    let summaries = [&serial, &windowed, &survey];
    assert_eq!(
        count,
        expected.len() * summaries.len(),
        "complete sequences"
    );
    for summary in summaries {
        assert_eq!(summary.owner_count, checked.owner_count, "owners");
        assert_eq!(summary.row_count, checked.row_count, "rows");
        assert!(
            matches!(summary.evidence, EvidenceStatus::Unassessed),
            "terminal evidence"
        );
    }
    Ok(survey)
}

fn compare_owner(owner: &LoadoutValueOwner, expected: &SelectedOwner) -> TestResult {
    assert_eq!(owner.record_index, expected.record_index, "physical order");
    assert_eq!(owner.entity_guid, expected.entity_guid, "identity");
    assert_eq!(owner.entity_kind, expected.entity_kind, "kind");
    assert!(
        matches!(owner.evidence, EvidenceStatus::Unassessed),
        "owner evidence"
    );
    assert_eq!(owner.row.is_some(), expected.row.is_some(), "emitted row");
    if let (Some(row), Some(expected)) = (&owner.row, &expected.row) {
        sdk_marker_values::check(std::slice::from_ref(expected), std::slice::from_ref(row))?;
    }
    Ok(())
}

#[test]
fn loadout_values_preserve_shared_xml_and_physical_configuration_links() -> TestResult {
    let (_folder, archive) = shared_xml_fixture()?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let summary = compare_visits(&parsed, LoadoutOwnerSelection::Ships)?;
    assert_eq!(summary.row_count, 2, "both Ship roots");
    Ok(())
}

#[test]
fn loadout_values_distinguish_admitted_empty_items_and_failed_xml() -> TestResult {
    let (_folder, archive) = fixture()?;
    let entry = DataForgeEntry::read(&archive)?;
    let item = record_index(&entry, EMPTY_LOADOUT)?;
    let broken = record_index(&entry, BROKEN)?;
    let session = CatalogQuerySession::from_entry(&archive, &entry, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let selection = CatalogRecordSelection::RecordIndex(item);
    let summary = parsed
        .values_only()
        .visit_loadouts(selection, None, |owner| -> TestResult {
            assert!(owner.row.is_none(), "portless Item");
            assert!(owner.resolution_error.is_none(), "the root resolved");
            assert!(owner.issues().is_empty(), "the empty Item has no issues");
            Ok(())
        })?;
    assert_eq!(summary.owner_count, 1, "admitted owner");
    let selection = CatalogRecordSelection::RecordIndex(broken);
    let values = parsed.values_only().read_loadouts(selection, None)?;
    assert_eq!(values.summary.owners_with_issues, 1, "broken XML");
    let checked = parsed.read_loadouts(selection, None)?;
    assert!(
        !checked.dependencies.is_complete(),
        "checked coverage remains local to its call"
    );
    sdk_marker_values::check(&checked.rows, &values.rows)?;
    let empty = parsed
        .values_only()
        .read_loadouts(CatalogRecordSelection::RecordIndex(u32::MAX), None)?;
    assert_eq!(empty.summary.owner_count, 0, "missing owner");
    assert!(
        matches!(empty.summary.evidence, EvidenceStatus::Unassessed),
        "empty result is unassessed"
    );
    Ok(())
}

#[test]
fn values_retain_malformed_item_admission_indices() -> TestResult {
    const ENTITY: &str = p4kx_assembly::ENTITY_TYPE;
    let item = TestRecord::new(
        1,
        ENTITY,
        "EntityClassDefinition.LoadoutAdmission",
        "libs/foundry/records/entities/scitem/fixture/admission.xml",
    );
    let database = DataForgeBuilder::new()
        .structure(TestStruct::new(ENTITY).field("Components", TestType::Bool))
        .record(item.value("Components", TestValue::Bool(true)));
    let (_folder, archive) = common::open(&database, DcbOrigin::Encrypted)?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let empty = parsed.values_only().read_loadouts(ALL, None)?;
    assert!(empty.rows.is_empty(), "malformed Item omitted");
    assert_eq!(
        empty.summary.selection.incomplete_fields,
        [0],
        "physical admission error"
    );
    Ok(())
}

#[test]
fn missing_and_empty_override_values_remain_distinct() -> TestResult {
    const PATH: &str = "Scripts/Entities/Vehicles/Implementations/Xml/port_values.xml";
    const XML: &[u8] = br#"<Vehicle><Parts>
        <Part name="missing" class="ItemPort"><ItemPort id="a" display_name="name"><Types>
            <Type id="first" type="WeaponGun" subtypes="Gun"/>
        </Types></ItemPort></Part>
        <Part name="empty" class="ItemPort"><ItemPort id="b"><Types>
            <Type id="second" type="WeaponGun"/>
        </Types></ItemPort></Part>
    </Parts><Modifications><Modification name="Custom"><Elems>
        <Elem idRef="a" name="display_name"/>
        <Elem idRef="first" name="subtypes"/>
        <Elem idRef="b" name="display_name"/>
        <Elem idRef="b" name="display_name" value=""/>
        <Elem idRef="second" name="subtypes" value=""/>
    </Elems></Modification></Modifications></Vehicle>"#;
    let ship = TestEntity::new(
        1,
        "ACME_PortValues",
        "libs/foundry/records/entities/spaceships/port_values.xml",
    )
    .vehicle(PATH, "Custom");
    let database = entity_schema(DataForgeBuilder::new()).record(ship.record());
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .entry(TestEntry::stored(format!("Data/{PATH}"), XML))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let checked = parsed.read_loadouts(ALL, None)?;
    let values = parsed.values_only().read_loadouts(ALL, None)?;
    sdk_marker_values::check(&checked.rows, &values.rows)?;
    let [ship] = values.rows.as_slice() else {
        return Err("one Ship".into());
    };
    let [missing, empty] = ship.ports() else {
        return Err("two XML ports".into());
    };
    assert_eq!(
        missing.source_display_name_key().value(),
        None,
        "omitted value"
    );
    assert_eq!(
        empty.source_display_name_key().value().map(String::as_str),
        Some(""),
        "authored empty value"
    );
    Ok(())
}

#[test]
fn unassessed_loadouts_stop_on_cancellation_and_the_first_visitor_error() -> TestResult {
    let (_folder, archive) = fixture()?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let values = parsed.values_only();
    let mut count = 0;
    let stopped = values.visit_loadout_owners_parallel(
        LoadoutOwnerSelection::Records(ALL),
        NonZeroUsize::MAX,
        None,
        |_| {
            count += 1;
            Err(Stop::Visitor)
        },
    );
    assert!(matches!(stopped, Err(Stop::Visitor)), "first visitor error");
    let cancel = CancelToken::new();
    let cancelled = values.visit_loadouts(ALL, Some(&cancel), |_| {
        count += 1;
        cancel.cancel();
        Ok::<_, CatalogError>(())
    });
    assert!(
        matches!(cancelled, Err(CatalogError::Cancelled)),
        "mid-visit cancellation"
    );
    assert_eq!(count, 2, "no later callbacks");
    assert!(
        matches!(
            values.read_loadouts(ALL, Some(&cancel)),
            Err(CatalogError::Cancelled)
        ),
        "before selection"
    );
    Ok(())
}
