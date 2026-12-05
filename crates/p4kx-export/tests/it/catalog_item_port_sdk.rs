// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ItemPortSnapshot, with_item_ports,
};
use p4kx_export::{CatalogError, build_catalog};
use p4kx_extraction::{
    CancelToken, DataForgeEntry, Filter, SourceLocation, SourceUseRole, Value as Raw,
};

use super::{Layout, OWNER, PORTS, TestResult, common, database, proof};

#[test]
fn selected_item_ports_keep_canonical_markers_and_original_encrypted_port_names() -> TestResult {
    let (_folder, archive) =
        common::open(&database(Layout::Complete), common::DcbOrigin::Encrypted)?;
    let entry = DataForgeEntry::read(&archive)?;
    let filter = Filter::parse("*align_owner*")?;
    let mut options = common::options();
    options.filter = Some(&filter);
    let catalogs = FixtureCatalogs::build(&archive, &entry, options)?;
    let expected = proof::rows(&catalogs.markers, PORTS)?;
    check_original_names(&catalogs, &entry)?;
    assert_eq!(expected.len(), 1, "exactly the selected owner's container");
    CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?
    .with_item_ports(
        CatalogRecordSelection::Guid(common::guid(OWNER).parse()?),
        None,
        |snapshot| {
            assert!(matches!(
                snapshot.availability,
                DatasetAvailability::Available
            ));
            let [row] = snapshot.rows.as_slice() else {
                return Err("one selected physical port container".into());
            };
            assert_eq!(row.owner_record_index().value(), Some(&0));
            assert_eq!(row.component_ordinal().value(), Some(&1));
            assert_eq!(&[serde_json::to_value(row)?], expected);
            check_names_and_sources(&snapshot)
        },
    )?
}

fn check_original_names(catalogs: &FixtureCatalogs, entry: &DataForgeEntry) -> TestResult {
    let source = entry.open()?;
    let tree = source
        .record(0)
        .ok_or("physical owner with two declared ports")?
        .tree()?;
    let mut names = Vec::new();
    tree.root().visit_owned_values(|value| {
        if let Raw::String(name) = value.value()
            && value.field_name() == "Name"
            && matches!(*name, "mount" | "future")
        {
            names.push((*name, value.ordinal()));
        }
    });
    assert!(
        names.iter().map(|(name, _)| *name).eq(["mount", "future"]),
        "both original port fields keep their authored order"
    );
    for (ordinal, (name, event)) in names.into_iter().enumerate() {
        let event = u64::try_from(event)?;

        let path = format!("{PORTS}/0/ports/value/{ordinal}/value/name");
        let inputs = catalogs.contributors(&path)?;
        assert!(inputs.iter().any(|source| source.role() == SourceUseRole::Payload &&
            matches!(source.location(), SourceLocation::Subresource {namespace, indices, field}
            if namespace == "dataforgeValue" && indices.as_slice() == [0, event] && field == "$value")),
            "the {name} field uses its original physical slot");
    }
    Ok(())
}

fn check_names_and_sources(snapshot: &ItemPortSnapshot<'_>) -> TestResult {
    assert_marker_inventory(&snapshot.source_inventory);
    let [container] = snapshot.rows.as_slice() else {
        return Err("one physical port container".into());
    };
    let ports = container.ports().value().ok_or("authored port list")?;
    assert_eq!(ports.len(), 2, "both authored port slots are present");
    for (ordinal, (cell, name)) in ports.iter().zip(["mount", "future"]).enumerate() {
        let port = cell.value().ok_or("authored port slot")?;
        assert_eq!(
            port.port_ordinal().value(),
            Some(&u32::try_from(ordinal)?),
            "the physical port position is stable"
        );
        assert_eq!(
            port.name().value(),
            Some(&name),
            "the authored port name is retained"
        );
        let origin = port.name().origin();
        assert_eq!(
            origin.contains_encrypted_source(),
            Some(true),
            "the port name uses the encrypted DCB"
        );
        assert!(
            origin.source_uses_refs().is_empty(),
            "the public port name carries the encryption marker"
        );
    }
    Ok(())
}

#[test]
fn item_port_scope_retains_its_faults_and_excludes_unrelated_component_failures() -> TestResult {
    for (layout, expected) in [(Layout::UnrelatedInvalid, 0), (Layout::Unreadable, 1)] {
        let (_folder, archive) = common::open(&database(layout), common::DcbOrigin::Plain)?;
        assert!(
            matches!(
                build_catalog(&archive, common::options().with_full_provenance()),
                Err(CatalogError::IncompleteExport(_))
            ),
            "the full export observes the invalid field"
        );
        let (count, incomplete, unreadable) = with_item_ports(
            &archive,
            CatalogRecordSelection::RecordIndex(0),
            CatalogLanguageSelection::Selected(&[]),
            None,
            |result| {
                (
                    result.rows.len(),
                    result.coverage.incomplete_fields,
                    result.coverage.unreadable_bodies,
                )
            },
        )?;
        assert_eq!(count, 1, "retain the actual port component");
        assert_eq!(
            incomplete.len(),
            expected,
            "only note failures in the requested projector"
        );
        assert!(
            unreadable.is_empty(),
            "the Record tree was successfully read"
        );
    }
    Ok(())
}

#[test]
fn cancelled_item_ports_never_invoke_the_callback() -> TestResult {
    let (_folder, archive) = common::open(&database(Layout::Complete), common::DcbOrigin::Plain)?;
    let cancel = CancelToken::new();
    cancel.cancel();
    let result: Result<(), CatalogError> = with_item_ports(
        &archive,
        CatalogRecordSelection::RecordIndex(0),
        CatalogLanguageSelection::Selected(&[]),
        Some(&cancel),
        |_| panic!("a cancelled read has no result"),
    );
    assert!(matches!(result, Err(CatalogError::Cancelled)));
    Ok(())
}
