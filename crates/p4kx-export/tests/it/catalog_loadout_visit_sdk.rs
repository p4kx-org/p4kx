// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use super::{fixture, record_index};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::loadouts_fixture::{ALPHA, BROKEN, EMPTY_LOADOUT, SNUB};
use crate::loadouts_support;
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};
use crate::sdk_fixture_languages::NO_LANGUAGES;
use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::equipment::{
    AlignmentDependencyState, AlignmentRole, Loadout, LoadoutOwnerKind, LoadoutOwnerSelection,
    visit_loadouts_from,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, CancelToken, DataForgeEntry, Guid, PhysicalSourceKind};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestLoadout, TestPort, entity_schema,
};

#[path = "catalog_loadout_consumer_slots.rs"]
mod consumer_slots;

const UNMOUNTED_PART: &str = "ACME_Unmounted";
const UNMOUNTED_PORT: &str = "spare_slot";

#[test]
fn owned_loadout_visits_match_catalog_rows_and_original_sources() -> TestResult {
    let (_folder, archive) = fixture()?;
    let entry = DataForgeEntry::read(&archive)?;
    let catalog = FixtureCatalogs::build(&archive, &entry, loadouts_support::options(None))?;
    let rows = catalog.markers["loadouts"]
        .as_array()
        .ok_or("Catalog Loadouts")?;
    let mut expected = rows.iter().enumerate();
    let mut malformed_seen = false;
    let result = CatalogQuerySession::from_entry(&archive, &entry, NO_LANGUAGES, None)?
        .visit_loadouts::<Box<dyn Error>>(CatalogRecordSelection::All, None, |snapshot| {
            assert_marker_inventory(&snapshot.source_inventory);
            if let Some(row) = &snapshot.row {
                let wire = serde_json::to_value(row)?;
                let (position, canonical) = expected.next().ok_or("canonical loadout row")?;
                assert_eq!(&wire, canonical, "canonical row and order");
                assert_owner_scope(&catalog, position, row.entity_guid())?;
                verify_docking(row)?;
            }
            if snapshot.entity_guid == loadouts_support::guid(BROKEN).parse::<Guid>()? {
                malformed_seen = true;
                assert!(
                    !snapshot.dependencies.is_complete(),
                    "the invalid vehicle XML leaves a scoped dependency failure"
                );
            }
            Ok(())
        })?;
    assert!(expected.next().is_none(), "all canonical rows were visited");
    assert_eq!(result.row_count, rows.len(), "the terminal row count");
    assert!(
        result.owner_count >= result.row_count,
        "selected owner census"
    );
    assert!(malformed_seen, "the broken Ship remains visible");
    assert!(
        !result.dependencies_complete,
        "owner dependency errors remain visible in the terminal summary"
    );
    Ok(())
}

fn verify_docking(row: &Loadout) -> TestResult {
    let owner = row.entity_guid().to_string();
    if owner == loadouts_support::guid(ALPHA) {
        let dock = row
            .ports()
            .iter()
            .find(|port| port.name().value().is_some_and(|name| name == "hangar"))
            .ok_or("original dock port")?;
        assert!(
            dock.docked_vehicle() && dock.ports().is_empty(),
            "a docked vehicle's own Loadout is deferred"
        );
        assert_eq!(
            dock.docked_vehicle_origin().contains_encrypted_source(),
            Some(true),
            "the SDK retains the marker of the encrypted classifier"
        );
    }
    if owner == loadouts_support::guid(SNUB) {
        assert!(
            row.ports()
                .iter()
                .any(|port| port.name().value().is_some_and(|name| name == "snub_gun")),
            "the deferred vehicle can be read as its own owner"
        );
    }
    Ok(())
}

fn assert_owner_scope(catalog: &FixtureCatalogs, position: usize, owner: Guid) -> TestResult {
    let owner = owner.to_string();
    let sources = catalog.row_sources(&format!("/loadouts/{position}"))?;
    let owns_vehicle = owner == loadouts_support::guid(ALPHA);
    if owns_vehicle || owner == loadouts_support::guid(SNUB) {
        let vehicle_observed = sources.iter().any(|source| {
            matches!(source.kind(), PhysicalSourceKind::ArchiveEntry(entry)
                if entry.path().value().and_then(|path| path.rsplit(['\\', '/']).next())
                    .is_some_and(|name| name.eq_ignore_ascii_case("ACME_Alpha.xml")))
        });
        assert_eq!(
            vehicle_observed, owns_vehicle,
            "vehicle XML remains exclusive to the owner whose resolver read it"
        );
    }
    Ok(())
}

#[test]
fn shared_loadout_inputs_preserve_nested_rows_and_owner_evidence() -> TestResult {
    let (_folder, archive) = shared_xml_fixture()?;
    let session = CatalogQuerySession::open(&archive, NO_LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let expected =
        [0, 1].map(|index| parsed.read_loadouts(CatalogRecordSelection::RecordIndex(index), None));
    let [first, second] = expected;
    let expected = [first?, second?];
    let mut seen = Vec::new();
    let summary = parsed.visit_loadout_owners::<Box<dyn Error>>(
        LoadoutOwnerSelection::Ships,
        None,
        |snapshot| {
            let index = usize::try_from(snapshot.record_index)?;
            let cold = expected.get(index).ok_or("a physical fixture Ship")?;
            let row = snapshot.row.as_ref().ok_or("a resolved Ship row")?;
            assert!(
                row.ports().iter().any(|port| !port.ports().is_empty()),
                "the shared XML retains the mounted rack and its child ports"
            );
            assert_eq!(
                serde_json::to_value(row)?,
                serde_json::to_value(cold.rows.first().ok_or("an uncached Ship row")?)?
            );
            assert_marker_inventory(&snapshot.source_inventory);
            assert_eq!(snapshot.dependencies.alignment, cold.dependencies.alignment);
            for role in [AlignmentRole::Port, AlignmentRole::Attachment] {
                assert!(
                    snapshot.dependencies.alignment.iter().any(|dependency| {
                        dependency.record_index == 2
                            && dependency.role == role
                            && dependency.state == AlignmentDependencyState::Complete
                    }),
                    "both Ships reach the shared rack's {role:?} projection"
                );
            }
            assert!(snapshot.dependencies.is_complete());
            seen.push(snapshot.record_index);
            Ok(())
        },
    )?;
    assert_eq!(seen, [0, 1]);
    assert_eq!(summary.row_count, 2);
    assert!(summary.dependencies_complete);
    Ok(())
}

fn shared_xml_fixture() -> TestResult<(tempfile::TempDir, Archive)> {
    let mut database = entity_schema(DataForgeBuilder::new().version(8));
    for (id, name) in [(0x31, "ACME_First"), (0x32, "ACME_Second")] {
        database = database.record(
            TestEntity::new(
                id,
                name,
                format!("libs/foundry/records/entities/spaceships/{name}.xml"),
            )
            .loadout(TestLoadout::Xml("synthetic/shared.xml".to_owned()))
            .record(),
        );
    }
    database = database.record(
        TestEntity::new(
            0x33,
            "ACME_Rack",
            "libs/foundry/records/entities/scitem/ships/rack.xml",
        )
        .attach_type("WeaponGun")
        .port(TestPort::new("nested"))
        .record(),
    );
    database = database.record(
        TestEntity::new(
            0x34,
            UNMOUNTED_PART,
            "libs/foundry/records/entities/scitem/ships/unmounted.xml",
        )
        .attach_type("WeaponGun")
        .port(TestPort::new(UNMOUNTED_PORT).sizes(1, 2))
        .record(),
    );
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()).encrypted())
        .entry(TestEntry::stored(
            "Data/synthetic/shared.xml",
            r#"<Loadout><Loadouts><Include loadout="synthetic/child.xml"/></Loadouts></Loadout>"#,
        ))
        .entry(
            TestEntry::stored(
                "Data/synthetic/child.xml",
                r#"<Loadout><Items><Item portName="rack" itemName="ACME_Rack"/></Items></Loadout>"#,
            )
            .encrypted(),
        )
        .write_to(&path)?;
    Ok((
        folder,
        Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?,
    ))
}

#[test]
fn narrow_visits_preserve_complete_rows_and_empty_owners() -> TestResult {
    let (_directory, archive) = fixture()?;
    check_narrow_visits(&archive)?;
    let (_directory, archive, _) = shared_guid_fixture()?;
    check_narrow_visits(&archive)
}

#[derive(Debug, PartialEq)]
struct SelectedOwner {
    record_index: u32,
    entity_guid: Guid,
    entity_kind: LoadoutOwnerKind,
    row: Option<serde_json::Value>,
}

fn selected_owners(
    archive: &Archive,
    entry: &DataForgeEntry,
    selection: CatalogRecordSelection,
) -> TestResult<Vec<SelectedOwner>> {
    let mut owners = Vec::new();
    let summary =
        visit_loadouts_from::<Box<dyn Error>>(archive, entry, selection, None, |owner| {
            assert_marker_inventory(&owner.source_inventory);
            owners.push(SelectedOwner {
                record_index: owner.record_index,
                entity_guid: owner.entity_guid,
                entity_kind: owner.entity_kind,
                row: owner.row.as_ref().map(serde_json::to_value).transpose()?,
            });
            Ok(())
        })?;
    assert_eq!(
        summary.owner_count,
        owners.len(),
        "each selected owner must be visited once"
    );
    assert_eq!(
        summary.row_count,
        owners.iter().filter(|owner| owner.row.is_some()).count(),
        "only owners with a loadout contribute rows"
    );
    Ok(owners)
}

fn check_narrow_visits(archive: &Archive) -> TestResult {
    let entry = DataForgeEntry::read(archive)?;
    let owners = selected_owners(archive, &entry, CatalogRecordSelection::All)?;
    assert!(
        !owners.is_empty(),
        "the selection comparison needs physical owners"
    );
    for group in owners.chunk_by(|left, right| left.entity_guid == right.entity_guid) {
        let first = group.first().ok_or("empty GUID group")?;
        assert_eq!(
            selected_owners(
                archive,
                &entry,
                CatalogRecordSelection::Guid(first.entity_guid)
            )?,
            group,
            "all physical occurrences of the selected GUID",
        );
        for owner in group {
            assert_eq!(
                selected_owners(
                    archive,
                    &entry,
                    CatalogRecordSelection::RecordIndex(owner.record_index)
                )?,
                std::slice::from_ref(owner),
                "the exact physical owner and its complete optional marker row",
            );
        }
    }
    Ok(())
}

#[test]
fn owned_loadout_visits_keep_guid_ties_and_exact_record_selection() -> TestResult {
    let (_folder, archive, guid) = shared_guid_fixture()?;
    let entry = DataForgeEntry::read(&archive)?;
    let cases: [(CatalogRecordSelection, &[u32]); 3] = [
        (CatalogRecordSelection::All, &[1, 0, 2]),
        (CatalogRecordSelection::Guid(guid), &[0, 2]),
        (CatalogRecordSelection::RecordIndex(2), &[2]),
    ];
    for (selection, expected) in cases {
        let mut order = Vec::new();
        let summary =
            visit_loadouts_from::<CatalogError>(&archive, &entry, selection, None, |snapshot| {
                assert!(snapshot.row.is_some(), "an empty Ship has a Loadout row");
                order.push(snapshot.record_index);
                Ok(())
            })?;
        assert_eq!(
            order.as_slice(),
            expected,
            "GUID order and original physical ties"
        );
        assert_eq!(summary.row_count, expected.len(), "every selected Ship");
        assert!(summary.dependencies_complete, "empty valid Ships resolve");
    }
    Ok(())
}

fn shared_guid_fixture() -> TestResult<(tempfile::TempDir, Archive, Guid)> {
    const SHARED: u128 = 0xa1;
    let guid = loadouts_support::guid(SHARED).parse()?;
    let forge = [
        (SHARED, "ACME_First"),
        (0x10, "ACME_Early"),
        (SHARED, "ACME_Second"),
    ]
    .into_iter()
    .fold(
        entity_schema(DataForgeBuilder::new()),
        |builder, (key, name)| {
            builder.record(
                TestEntity::new(
                    key,
                    name,
                    format!("libs/foundry/records/entities/spaceships/{name}.xml"),
                )
                .record(),
            )
        },
    );
    let (folder, archive) = common::open(&forge, DcbOrigin::Encrypted)?;
    Ok((folder, archive, guid))
}

#[derive(Debug)]
enum Stop {
    Visitor,
    Catalog(CatalogError),
}

impl From<CatalogError> for Stop {
    fn from(error: CatalogError) -> Self {
        Self::Catalog(error)
    }
}

#[test]
fn owned_loadout_visits_stop_on_visitor_error_or_cancellation() -> TestResult {
    let (_folder, archive) = fixture()?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let mut callbacks = 0;
    let rejected = session.visit_loadouts(CatalogRecordSelection::All, None, |_| {
        callbacks += 1;
        Err(Stop::Visitor)
    });
    assert!(
        matches!(rejected, Err(Stop::Visitor)),
        "original callback error"
    );
    assert_eq!(callbacks, 1, "failure stops after one owner");

    let parsed = session.parsed(None)?;
    let token = CancelToken::new();
    let mut callbacks = 0;
    let cancelled =
        parsed.visit_loadouts::<Stop>(CatalogRecordSelection::All, Some(&token), |_| {
            callbacks += 1;
            token.cancel();
            Ok(())
        });
    assert!(
        matches!(cancelled, Err(Stop::Catalog(CatalogError::Cancelled))),
        "cancellation prevents a final summary"
    );
    assert_eq!(callbacks, 1, "cancellation prevents later callbacks");
    Ok(())
}

#[test]
fn admitted_empty_item_has_no_row_and_absent_selection_has_no_owner() -> TestResult {
    let (_folder, archive) = fixture()?;
    let entry = DataForgeEntry::read(&archive)?;
    let item = record_index(&entry, EMPTY_LOADOUT)?;
    for (index, expected) in [(item, Some(item)), (u32::MAX, None)] {
        let mut seen = None;
        let summary = visit_loadouts_from::<CatalogError>(
            &archive,
            &entry,
            CatalogRecordSelection::RecordIndex(index),
            None,
            |snapshot| {
                assert!(
                    snapshot.row.is_none(),
                    "a resolved Item without ports has no row"
                );
                assert!(
                    snapshot.dependencies.resolver.failed_records().is_empty()
                        && snapshot.dependencies.resolver.failed_entries().is_empty(),
                    "the authored empty case is distinct from a failed source read"
                );
                assert!(
                    seen.replace(snapshot.record_index).is_none(),
                    "one exact owner"
                );
                Ok(())
            },
        )?;
        assert_eq!(
            seen, expected,
            "known empty Item and absent selection differ"
        );
        assert_eq!(summary.row_count, 0, "no canonical row was delivered");
        assert_eq!(
            summary.owner_count,
            usize::from(expected.is_some()),
            "only the authored empty owner reached the resolver"
        );
    }
    Ok(())
}

#[path = "catalog_loadout_owner_selection_sdk.rs"]
mod owner_selection;

#[path = "catalog_loadout_parallel_sdk.rs"]
mod parallel;

#[path = "catalog_loadout_port_reuse_sdk.rs"]
mod port_reuse;
