// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, HaulingTargetBinding,
    ParsedCatalogQueries, SourceArenaOutput, SourcePayload, SourceRecordReference, SourceValueRef,
};
use p4kx_export::{CatalogPublicationMode, Filter};
use p4kx_extraction::{DataForgeEntry, InputScope, SourceLocation, SourceValueState};

use super::fixture::{GENERATOR, hauling_database};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult, guid};
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

const GENERATOR_ROW: &str = "/definitions/contractGenerators/rows/0";

#[test]
fn hauling_override_bindings_join_original_arrays_to_location_entities() -> TestResult {
    let database = hauling_database();
    let (_folder, archive) = common::open(&database, DcbOrigin::Encrypted)?;
    let entry = DataForgeEntry::read(&archive)?;
    let mut options = common::options();
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    let catalog = FixtureCatalogs::build(&archive, &entry, options)?;
    let query = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = query.parsed(None)?;
    parsed.with_contract_generators(
        CatalogRecordSelection::Guid(guid(GENERATOR).parse()?),
        None,
        |snapshot| -> TestResult {
            assert_marker_inventory(&snapshot.source_inventory);
            let [generator] = snapshot.rows.as_slice() else {
                return Err("one generator source owner".into());
            };
            let [contract, sub] = generator.hauling_target_bindings() else {
                return Err("contract and sub-contract target bindings".into());
            };
            let [first, _, repeated] = verify_hauling_arrays(generator.source(), contract, sub)?
            else {
                return Err("exact contract pickup slots".into());
            };
            let source = generator
                .source()
                .value(*first)
                .ok_or("pickup element")?
                .value();
            let Some(SourcePayload::RecordReference { value: reference }) = source.value() else {
                return Err("original typed location reference".into());
            };
            assert_eq!(
                catalog.markers.pointer(GENERATOR_ROW),
                Some(&serde_json::to_value(generator)?),
                "the typed Generator retains the same authored bindings and arena as the catalog"
            );
            let record_index = generator
                .header()
                .record_index()
                .value()
                .copied()
                .ok_or("the original Generator index")?;
            verify_pickup_occurrences(&catalog, record_index, *first, *repeated)?;
            verify_target_selection(&parsed, reference)
        },
    )??;
    Ok(())
}

fn verify_pickup_occurrences(
    catalog: &FixtureCatalogs,
    owner: u32,
    first: SourceValueRef,
    repeated: SourceValueRef,
) -> TestResult {
    assert_ne!(
        first.value_index(),
        repeated.value_index(),
        "repeated targets occupy distinct original slots"
    );
    for slot in [first.value_index(), repeated.value_index()] {
        let path = format!("{GENERATOR_ROW}/source/values/{slot}/value");
        assert!(catalog.contributors(&path)?.iter().any(|used| {
            used.scope() == InputScope::Payload && matches!(used.location(),
                SourceLocation::Subresource { namespace, indices, field }
                if namespace == "dataforgeValue" && indices.as_slice() == [u64::from(owner), slot] && field == "$value")
        }), "the Full producer binds each pickup occurrence to its physical owner and value position");
    }
    Ok(())
}

fn verify_hauling_arrays<'view>(
    arena: &'view SourceArenaOutput<'_>,
    contract: &HaulingTargetBinding,
    sub: &HaulingTargetBinding,
) -> TestResult<&'view [SourceValueRef]> {
    let pickup = array(arena, contract.pick_up_target_types())?;
    let [_, null, _] = pickup else {
        return Err("exact contract pickup slots".into());
    };
    let dropoff = array(arena, sub.drop_off_target_types())?;
    assert_eq!(
        pickup.len(),
        3,
        "the contract pickup array retains its three slots"
    );
    assert_eq!(
        dropoff.len(),
        1,
        "the sub-contract drop-off array retains its single slot"
    );
    assert!(
        array(arena, sub.pick_up_target_types())?.is_empty(),
        "the sub-contract pickup array remains empty"
    );
    assert!(
        array(arena, contract.drop_off_target_types())?.is_empty(),
        "the contract drop-off array remains empty"
    );
    assert_eq!(
        arena.value(*null).ok_or("null array slot")?.value().state(),
        SourceValueState::Null,
        "the authored null pickup target keeps its original position"
    );
    Ok(pickup)
}

fn verify_target_selection(
    parsed: &ParsedCatalogQueries<'_>,
    reference: &SourceRecordReference<'_>,
) -> TestResult {
    let index = reference.resolved_index().ok_or("physical target")?;
    parsed.with_location_entity_declarations(
        CatalogRecordSelection::RecordIndex(index),
        None,
        None,
        |locations| {
            assert_marker_inventory(&locations.source_inventory);
            assert!(
                locations.resolve(reference).is_some(),
                "same physical owner"
            );
        },
    )?;
    let filter = Filter::new("fictional_excluded_target");
    for (selection, filter, included) in [
        (CatalogRecordSelection::RecordIndex(index), None, true),
        (CatalogRecordSelection::All, Some(&filter), false),
    ] {
        parsed.values_only().with_location_entity_declarations(
            selection,
            filter,
            None,
            |locations| {
                assert_eq!(
                    locations.resolve(reference).is_some(),
                    included,
                    "the same physical join respects the active selection"
                );
            },
        )?;
    }
    parsed.with_location_entity_declarations(
        CatalogRecordSelection::All,
        Some(&filter),
        None,
        |locations| {
            assert_marker_inventory(&locations.source_inventory);
            assert!(
                locations.resolve(reference).is_none(),
                "the filtered target row is excluded from the join"
            );
            assert!(
                reference.resolved_index().is_some(),
                "source resolution remains independent"
            );
        },
    )?;
    Ok(())
}

fn array<'view>(
    arena: &'view SourceArenaOutput<'_>,
    reference: Option<SourceValueRef>,
) -> TestResult<&'view [SourceValueRef]> {
    let node = arena
        .value(reference.ok_or("authored array binding")?)
        .ok_or("array cell")?;
    let Some(SourcePayload::Array { elements }) = node.value().value() else {
        return Err("original array".into());
    };
    Ok(elements)
}
