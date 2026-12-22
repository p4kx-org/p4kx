// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    FieldOrigin, Guid, InputScope, SourceInput, SourceLocation, SourceUseRole, SourceUses,
    SourceValue,
};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestLoadout, TestLoadoutEntry,
    TestPort, entity_schema, test_key,
};
use serde_json::json;

use super::DefaultMountIndex;
use super::counts::MountCounts;
use super::values::ItemMounts;
use crate::CatalogError;
use crate::catalog_queries::equipment::{LoadoutPort, MountEditability, MountFlags};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::guid_text::CatalogGuid;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
fn classification_partitions_states_and_counts_swap_independently() {
    let source = SourceUses::default();
    let mut counts = MountCounts::default();
    let mut port = LoadoutPort::named(source.value(SourceValue::Absent, &[], false));
    let present = |editability, swap_only| {
        Some(MountFlags {
            editability,
            swap_only,
        })
    };
    for (state, expected) in [
        (
            SourceValue::Present(vec!["Editable", "swapONLY"]),
            present(MountEditability::Editable, true),
        ),
        (
            SourceValue::Present(vec!["UNEDITABLE"]),
            present(MountEditability::Uneditable, false),
        ),
        (
            SourceValue::Present(vec!["editable", "UNeditable", "swaponly"]),
            present(MountEditability::Conflicting, true),
        ),
        (
            SourceValue::Present(vec!["invisible"]),
            present(MountEditability::PresentUnmarked, false),
        ),
        (
            SourceValue::Present(vec![]),
            present(MountEditability::PresentUnmarked, false),
        ),
        (SourceValue::Absent, None),
        (SourceValue::Null, None),
        (SourceValue::Unreadable, None),
        (SourceValue::Invalid, None),
        (SourceValue::Unsupported, None),
    ] {
        port.flags = source
            .value(state, &[], true)
            .map(|words| words.into_iter().map(str::to_owned).collect());
        check_flags(&port, expected);
        MountCounts::observe(port.source_flags(), [&mut counts]);
    }
    assert_eq!(
        counts,
        MountCounts {
            editable: 1,
            uneditable: 1,
            present_unmarked: 2,
            absent_flags: 1,
            null_flags: 1,
            conflicting: 1,
            unreadable_flags: 3,
            swap_only: 2,
        },
        "each occurrence contributes one primary state and an independent swap condition"
    );
}

fn check_flags(port: &LoadoutPort, expected: Option<MountFlags>) {
    let mount = port.mount_flags();
    let mut exported = json!(mount);
    if expected.is_some() {
        exported["value"]["unknownWords"] = json!([]);
    }
    assert_eq!(
        json!(port)["mountFlags"],
        exported,
        "wire and SDK cells agree"
    );
    assert_eq!(
        mount.state(),
        port.source_flags().state(),
        "the projection preserves each source state"
    );
    assert_eq!(
        mount.origin(),
        port.source_flags().origin(),
        "the declaration supplies the same marker"
    );
    assert_eq!(
        mount.value(),
        expected.as_ref(),
        "the typed flags match the effective words"
    );
}

fn item(guid: u128, class: &str) -> TestEntity {
    TestEntity::new(
        guid,
        class,
        format!("libs/foundry/records/entities/scitem/ships/fixture/{class}.xml"),
    )
    .attach_type("Turret")
}

fn ship(guid: u128, class: &str) -> TestEntity {
    TestEntity::new(
        guid,
        class,
        format!("libs/foundry/records/entities/spaceships/{class}.xml"),
    )
    .vehicle("", "")
}

fn mixed_vehicle_fleet() -> [TestEntity; 4] {
    let target = item(11, "Target");
    let carrier = item(12, "Carrier")
        .port(TestPort::new("one").flags("$Editable swaponly"))
        .port(TestPort::new("two").flags("invisible"))
        .loadout(TestLoadout::Manual(vec![
            TestLoadoutEntry::reference("one", 11),
            TestLoadoutEntry::reference("two", 11),
        ]));
    let first = ship(20, "First")
        .port(TestPort::new("carrier"))
        .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::reference(
            "carrier", 12,
        )]));
    let second = ship(21, "Second")
        .port(TestPort::new("direct").flags("$Uneditable"))
        .port(TestPort::new("dangling"))
        .loadout(TestLoadout::Manual(vec![
            TestLoadoutEntry::reference("direct", 11),
            TestLoadoutEntry::reference("dangling", 404),
        ]));
    [target, carrier, first, second]
}

fn archive_with(
    fixture: &std::path::Path,
    entities: impl IntoIterator<Item = TestEntity>,
    extra: impl IntoIterator<Item = TestEntry>,
) -> TestResult<p4kx_extraction::Archive> {
    let database = entities
        .into_iter()
        .fold(entity_schema(DataForgeBuilder::new()), |builder, entity| {
            builder.record(entity.record())
        })
        .build();
    let path = fixture.join("Data.p4k");
    let builder =
        ArchiveBuilder::new().entry(TestEntry::stored("Data/Game2.dcb", database).encrypted());
    extra
        .into_iter()
        .fold(builder, ArchiveBuilder::entry)
        .write_to(&path)?;
    Ok(p4kx_extraction::Archive::open_with_key(
        path,
        Some(test_key()),
    )?)
}

#[test]
fn narrowed_mount_index_keeps_nested_occurrences_without_retaining_the_carrier() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = archive_with(folder.path(), mixed_vehicle_fleet(), [])?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let target = CatalogGuid("00000000-0000-0000-0000-00000000000b".parse()?);
    let mut selected = DefaultMountIndex::reduced();
    let _summary = session.visit_loadouts(CatalogRecordSelection::All, None, |owner| {
        if let Some(row) = &owner.row {
            selected.observe_selected(row, |_, guid| guid == target)?;
        }
        Ok::<(), CatalogError>(())
    })?;
    assert_eq!(
        selected.coverage().unresolved_ports,
        1,
        "fleet diagnostics include other targets"
    );
    assert_eq!(
        selected.items.len(),
        1,
        "only the selected target is retained"
    );
    let (item, encrypted) = selected.take_reduced(0, target)?;
    check_reduced_mounts(&item, encrypted);
    check_selected_paths(&session, target)
}

fn check_selected_paths(session: &CatalogQuerySession<'_>, target: CatalogGuid) -> TestResult {
    let summary = session.visit_items_with_default_mounts(
        CatalogRecordSelection::Guid(target.get()),
        None,
        |_, item| -> TestResult {
            let cell = item.default_mount_editability();
            let value = cell.value().ok_or("missing surveyed value")?;
            let mounts = value.mounts.as_deref().ok_or("missing occurrences")?;
            let paths = mounts
                .iter()
                .map(|entry| {
                    (
                        entry.position.loadout_record_index(),
                        entry.position.port_ordinals(),
                        entry.raw_flags.value().map(String::as_str),
                    )
                })
                .collect::<Vec<_>>();
            assert_eq!(
                paths,
                [
                    (2, &[0, 0][..], Some("$Editable swaponly")),
                    (2, &[0, 1][..], Some("invisible")),
                    (3, &[0][..], Some("$Uneditable")),
                ],
                "selection preserves both nested paths, the direct path and their original flags"
            );
            Ok(())
        },
    )?;
    assert_eq!(summary.items.row_count, 1, "only the target was delivered");
    Ok(())
}

#[test]
fn nested_and_direct_physical_mounts_group_counts_without_including_item_roots() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = archive_with(folder.path(), mixed_vehicle_fleet(), [])?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let mut reduced = DefaultMountIndex::reduced();
    let mut nested = None;
    let summary = session.visit_loadouts(CatalogRecordSelection::All, None, |owner| {
        if let Some(row) = &owner.row {
            if let Some(port) = row.port(&[0, 0]) {
                nested = Some(port.mount_flags());
            }
            reduced.observe(row)?;
        }
        Ok::<(), CatalogError>(())
    })?;
    assert!(
        summary.row_count >= 2,
        "both physical Ships emitted Loadouts"
    );
    let nested = nested.ok_or("the nested default mount must be visible to the visitor")?;
    check_nested(&nested);
    let coverage = reduced.coverage();
    assert_eq!(
        (
            coverage.vehicle_records,
            coverage.vehicles_with_issues,
            coverage.unresolved_ports
        ),
        (2, 1, 1),
        "only vehicle roots participate and the dangling port remains diagnosed"
    );
    let guid = CatalogGuid("00000000-0000-0000-0000-00000000000b".parse()?);
    let (aggregated, encrypted) = reduced.take_reduced(0, guid)?;
    check_reduced_mounts(&aggregated, encrypted);
    let (unobserved, marker) = reduced.take_reduced(99, guid)?;
    assert_eq!(
        unobserved.counts,
        MountCounts::default(),
        "unmounted physical Items have zero observations"
    );
    assert_eq!(
        unobserved.vehicle_record_count, 0,
        "an unobserved Item has no owner group"
    );
    assert_eq!(
        marker,
        Some(false),
        "an empty set adds no encrypted contributor"
    );
    Ok(())
}

fn check_nested(nested: &p4kx_extraction::SourcedValue<MountFlags>) {
    assert_eq!(
        nested.origin().contains_encrypted_source(),
        Some(true),
        "the nested slot retains the encrypted archive marker"
    );
    assert_eq!(
        nested.value(),
        Some(&MountFlags {
            editability: MountEditability::Editable,
            swap_only: true,
        }),
        "the visitor uses the same normalized words as the aggregate"
    );
}

fn check_reduced_mounts(aggregated: &super::DefaultMountEditability, encrypted: Option<bool>) {
    assert_eq!(
        aggregated.counts.editable, 1,
        "the nested editable slot counts once"
    );
    assert_eq!(
        aggregated.counts.uneditable, 1,
        "the second vehicle fixes the part"
    );
    assert_eq!(
        aggregated.counts.present_unmarked, 1,
        "visibility does not imply editability"
    );
    assert_eq!(
        aggregated.counts.swap_only, 1,
        "swap-only qualifies one nested occurrence"
    );
    assert_eq!(
        aggregated.vehicle_record_count, 2,
        "the physical fleet has two owners"
    );
    assert_eq!(
        aggregated
            .by_vehicle
            .iter()
            .map(|vehicle| vehicle.vehicle_record_index)
            .collect::<Vec<_>>(),
        [2, 3],
        "vehicle groups follow physical Record order"
    );
    assert!(
        aggregated.mounts.is_none(),
        "the reduced value keeps grouped counts"
    );
    assert_eq!(encrypted, Some(true), "the DCB payload is encrypted");
}

#[test]
fn canonical_evidence_unions_selectors_and_flags_and_keeps_occurrence_paths() -> TestResult {
    let sources = SourceUses::with_compact_use_refs();
    let input = sources.observe(SourceInput::Unknown, InputScope::Payload)?;
    let datum = |name: &str| {
        input.at(
            SourceLocation::Metadata { field: name.into() },
            SourceUseRole::Payload,
        )
    };
    let target = CatalogGuid(Guid::from_stored([1; 16]));
    let vehicle = CatalogGuid(Guid::from_stored([2; 16]));
    let item_use = datum("item")?;
    let item_origin = sources.origin(std::slice::from_ref(&item_use), true);
    let selection = datum("mountSelection")?;
    let flag = datum("flags")?;
    let flags = sources.value(
        SourceValue::Present(vec!["editable".to_owned()]),
        std::slice::from_ref(&flag),
        true,
    );
    let mut mounted = ItemMounts::new(target, super::Detail::Full);
    let raw_flags = sources.value(
        SourceValue::Present("$editable".to_owned()),
        std::slice::from_ref(&flag),
        true,
    );
    mounted.observe(7, vehicle, &[2, 0], &flags, Some(&raw_flags))?;
    mounted.add_origin(&sources.origin(std::slice::from_ref(&selection), true));
    mounted.add_origin(flags.origin());
    let mut index = DefaultMountIndex::default();
    index.items.insert(3, mounted);
    let row = index.take_full(3, target, &sources, &item_origin)?;
    let expected: FieldOrigin = sources.origin(&[item_use, selection, flag], true);
    assert_eq!(
        row.origin(),
        &expected,
        "all and only observed original uses reach the aggregate"
    );
    assert_eq!(
        serde_json::to_value(&row)?.pointer("/value/mounts/0/position/portOrdinals"),
        Some(&json!([2, 0])),
        "the occurrence keeps its root-to-leaf ordinals"
    );
    assert_eq!(
        row.value().map(|value| value.counts.editable),
        Some(1),
        "one physically editable mount"
    );
    Ok(())
}

#[path = "default_mount_provenance_tests.rs"]
mod provenance;
