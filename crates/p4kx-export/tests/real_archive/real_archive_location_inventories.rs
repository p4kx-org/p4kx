// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, HashSet};

use p4kx_export::catalog_queries::starmap::{
    InventoryLocation, InventoryRoute, LocationInventory, LocationInventorySnapshot,
    with_location_inventories_from,
};
use p4kx_export::catalog_queries::{
    CatalogRecordCoverage, CatalogRecordReference, CatalogRecordSelection, DatasetAvailability,
    DefinitionStatus,
};
use p4kx_extraction::{
    Archive, DataForgeEntry, Guid, RecordTree, SourceEncryption, SourcedValue, StructValue, Value,
};

use crate::real_archive_catalog_table_parity::{TestResult, require_marker_inventory};
use crate::real_archive_scoped_equipment_sdk::equipment_input::with_archive;
use crate::real_archive_verification::print_line;

#[test]
#[ignore = "installed Archive with P4KX_DATA_P4K and P4KX_NEW_SDK_BUILD"]
fn installed_location_inventories_match_original_records() -> TestResult {
    with_archive(verify)
}

fn verify(archive: &Archive) -> TestResult {
    let entry = DataForgeEntry::read(archive).map_err(|_| "read DataForge")?;
    let build = archive.build().ok_or("missing Build")?.change_number();
    let counts = with_location_inventories_from(
        archive,
        &entry,
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult<Counts> {
            if snapshot.build().map(p4kx_extraction::Build::change_number) != Some(build) {
                return Err("inventory snapshot belongs to a different Build".into());
            }
            compare(&entry, &snapshot)
        },
    )
    .map_err(|_| "read selected inventory declarations")??;
    print_line(&format!(
        "location inventories build={build} owners={} locations={} distinct_locations={} redirects={}",
        counts.owners,
        counts.locations,
        counts.distinct.len(),
        counts.redirects,
    ));
    Ok(())
}

#[derive(Default)]
struct Counts {
    owners: usize,
    locations: usize,
    distinct: HashSet<Guid>,
    redirects: usize,
}

fn compare(entry: &DataForgeEntry, snapshot: &LocationInventorySnapshot<'_>) -> TestResult<Counts> {
    require_marker_inventory(snapshot.source_inventory())?;
    if !matches!(snapshot.availability(), DatasetAvailability::Available)
        || snapshot.coverage() != &CatalogRecordCoverage::default()
        || snapshot.rows().is_empty()
    {
        return Err("expected a populated family with complete read coverage".into());
    }
    let marker = match entry.origin().encryption() {
        SourceEncryption::Encrypted => Some(true),
        SourceEncryption::Unencrypted => Some(false),
        _ => None,
    };
    let mut remaining = HashMap::new();
    for row in snapshot.rows() {
        let index = *present(row.header().record_index(), marker)?;
        if remaining.insert(index, row).is_some() {
            return Err("duplicate physical inventory owner".into());
        }
    }
    let forge = entry
        .open()
        .map_err(|_| "parse independent DataForge view")?;
    let mut counts = Counts::default();
    for record in forge.records() {
        if record.type_name().map_err(|_| "classify original Record")? != "LandingZoneInventory" {
            continue;
        }
        let row = remaining
            .remove(&record.index())
            .ok_or("missing physical owner")?;
        let tree = record
            .tree()
            .map_err(|_| "read original inventory declaration")?;
        compare_owner(&tree, row, marker, &mut counts)?;
    }
    if !remaining.is_empty() {
        return Err("unexpected inventory owner".into());
    }
    Ok(counts)
}

fn compare_owner(
    tree: &RecordTree<'_>,
    row: &LocationInventory<'_>,
    marker: Option<bool>,
    counts: &mut Counts,
) -> TestResult {
    compare_header(tree, row, marker)?;
    let mut registered = HashSet::new();
    let mut redirects = HashMap::new();
    compare_slots(
        row.locations(),
        tree.field("locations"),
        "InventoryLocation",
        marker,
        |slot, original| {
            let id = compare_link(
                original.field("location"),
                slot.location(),
                "StarMapObject",
                marker,
            )?;
            registered.insert(id);
            counts.locations += 1;
            counts.distinct.insert(id);
            compare_flags(slot, original, marker)
        },
    )?;
    compare_slots(
        row.location_redirects(),
        tree.field("locationRedirects"),
        "LandingZoneInventoryRedirect",
        marker,
        |slot, original| {
            let source = compare_link(
                original.field("location"),
                slot.location(),
                "StarMapObject",
                marker,
            )?;
            let destination = compare_link(
                original.field("inventoryLocation"),
                slot.inventory_location(),
                "StarMapObject",
                marker,
            )?;
            if redirects
                .insert(source, destination)
                .is_some_and(|old| old != destination)
            {
                return Err("conflicting original redirects".into());
            }
            counts.redirects += 1;
            Ok(())
        },
    )?;
    compare_routes(row, &registered, &redirects, marker)?;
    counts.owners += 1;
    Ok(())
}

fn compare_header(
    tree: &RecordTree<'_>,
    row: &LocationInventory<'_>,
    marker: Option<bool>,
) -> TestResult {
    if *present(&row.header().guid(), marker)? != tree.guid()
        || *present(row.header().record_path(), marker)? != tree.record_path()
    {
        return Err("inventory declaration identity differs".into());
    }
    compare_link(
        tree.field("containerParams"),
        row.container_params(),
        "InventoryContainer",
        marker,
    )?;
    Ok(())
}

fn compare_routes(
    row: &LocationInventory<'_>,
    registered: &HashSet<Guid>,
    redirects: &HashMap<Guid, Guid>,
    marker: Option<bool>,
) -> TestResult {
    if redirects.keys().any(|id| !registered.contains(id)) {
        return Err("unregistered original redirect source".into());
    }
    let index = row.location_index();
    for &start in registered {
        let mut end = start;
        let mut length = 0;
        while let Some(&next) = redirects.get(&end) {
            if !registered.contains(&next) || length >= redirects.len() {
                return Err("incomplete or cyclic original route".into());
            }
            end = next;
            length += 1;
        }
        match index.resolve(start) {
            InventoryRoute::NoRedirect if length == 0 => {}
            InventoryRoute::Redirected { destination, hops }
                if hops == length && *present(&destination.guid(), marker)? == end => {}
            _ => return Err("indexed route differs from original declarations".into()),
        }
    }
    Ok(())
}

fn compare_slots<T>(
    output: &SourcedValue<Vec<SourcedValue<T>>>,
    original: Option<&Value<'_>>,
    expected_type: &str,
    marker: Option<bool>,
    mut compare: impl FnMut(&T, &StructValue<'_>) -> TestResult,
) -> TestResult {
    let Some(Value::Array(values)) = original else {
        return Err("expected an original inventory array".into());
    };
    let rows = present(output, marker)?;
    if rows.len() != values.len() {
        return Err("physical inventory slot count differs".into());
    }
    for (cell, source) in rows.iter().zip(values.iter()) {
        let Value::Struct(fields) = source else {
            return Err("expected an original inventory class".into());
        };
        if fields.type_name() != expected_type {
            return Err("unexpected inventory slot family".into());
        }
        compare(present(cell, marker)?, fields)?;
    }
    Ok(())
}

fn compare_link(
    original: Option<&Value<'_>>,
    output: &SourcedValue<CatalogRecordReference>,
    expected_type: &str,
    marker: Option<bool>,
) -> TestResult<Guid> {
    let Some(Value::Reference(target)) = original else {
        return Err("expected a resolved original inventory reference".into());
    };
    let link = present(output, marker)?;
    if !matches!(link.status(), DefinitionStatus::Present)
        || *present(&link.guid(), marker)? != target.guid()
        || *present(link.target_record_index(), marker)? != target.record_index()
        || present(link.record_path(), marker)? != target.record_path()
        || present(link.target_type(), marker)? != target.type_name()
        || target.type_name() != expected_type
    {
        return Err("projected inventory target differs from the physical reference".into());
    }
    Ok(target.guid())
}

fn present<T>(cell: &SourcedValue<T>, marker: Option<bool>) -> TestResult<&T> {
    let origin = cell.origin();
    if origin.contains_encrypted_source() != marker || !origin.source_uses_refs().is_empty() {
        return Err("inventory field marker differs from the original Entry".into());
    }
    cell.value()
        .ok_or_else(|| "missing projected inventory field".into())
}

fn compare_flags(
    slot: &InventoryLocation,
    original: &StructValue<'_>,
    marker: Option<bool>,
) -> TestResult {
    for (name, flag) in [
        ("visibleToPlayer", slot.visible_to_player()),
        ("lawful", slot.lawful()),
        ("impoundLocation", slot.impound_location()),
    ] {
        let Some(Value::Bool(value)) = original.field(name) else {
            return Err("expected a boolean registration flag".into());
        };
        if present(flag, marker)? != value {
            return Err("registration flag differs".into());
        }
    }
    Ok(())
}
