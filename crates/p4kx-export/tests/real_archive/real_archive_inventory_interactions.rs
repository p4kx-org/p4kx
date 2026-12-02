// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ProvenanceMode,
};
use p4kx_extraction::{
    DataForgeEntry, Record, RecordTree, SourceEncryption, StructValue, TreeBuilder,
    Value as Original,
};
use serde_json::Value;

use crate::real_archive_catalog_table_parity::wire_row;
use crate::real_archive_item_components::cell;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification::print_line;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const COMPONENTS: &str = "Components";
const INTERACTABLE: &str = "SEntityInteractableParams";
const MACHINE: &str = "SInteractionStateMachineParams";
const KIOSK: &str = "KioskInteractionEntityComponentParams";
const KIOSK_VR_ALIGNMENT: &str = "supportWalkToAlignInVR";
const CARRYABLE: &str = "SEntityComponentCarryableParams";

#[path = "inventory_interaction_comparison.rs"]
mod comparison;
#[path = "inventory_interaction_fields.rs"]
mod fields;
#[path = "real_archive_kiosk_interaction.rs"]
mod installed_kiosk;
#[path = "inventory_interaction_nomination.rs"]
mod nomination;
#[path = "inventory_interaction_nomination_shape_tests.rs"]
mod nomination_shape_tests;
#[path = "inventory_interaction_arena.rs"]
pub(crate) mod original_arena;
#[path = "inventory_interaction_oracle_tests.rs"]
mod tests;

#[test]
#[ignore = "real Archive: configure the installed Build and pass --ignored"]
fn interaction_catalog_joins_original_component_and_target_slots() -> TestResult {
    equipment_input::with_archive(|archive| {
        let entry = DataForgeEntry::read(archive)?;
        let forge = entry.open()?;
        let mut trees = TreeBuilder::new();
        let owners = nomination::select(&forge, &mut trees)?;
        let session = CatalogQuerySession::from_entry(
            archive,
            &entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?
        .with_provenance_mode(ProvenanceMode::MarkersOnly);
        let parsed = session.parsed(None)?;
        let encrypted = match entry.origin().encryption() {
            SourceEncryption::Encrypted => Some(true),
            SourceEncryption::Unencrypted => Some(false),
            _ => None,
        };
        let mut comparison = comparison::Comparison {
            fields: fields::Fields(encrypted),
            counts: comparison::Counts::default(),
        };
        for index in &owners {
            let record = forge.record(*index).ok_or("nominated interaction Record")?;
            let tree = trees.build(&record)?;
            parsed.with_interactions(CatalogRecordSelection::RecordIndex(*index), None, |snapshot| {
                let coverage = snapshot.coverage();
                if snapshot.build() != archive.build()
                    || !matches!(snapshot.availability(), DatasetAvailability::Available)
                    || !snapshot.requested_languages().is_empty()
                    || !snapshot.available_languages().is_empty()
                    || !coverage.unreadable_headers.is_empty()
                    || !coverage.unreadable_bodies.is_empty()
                    || coverage.skipped_leftovers != 0
                {
                    return Err("scoped interaction SDK snapshot has different identity or incomplete selection".into());
                }
                compare_owner(&record, &tree, snapshot.rows().iter().map(wire_row), &mut comparison)
            })??;
        }
        report_witnesses(owners.len(), &comparison.counts)
    })
}

fn report_witnesses(owners: usize, counts: &comparison::Counts) -> TestResult {
    if [
        counts.components,
        counts.condition_members,
        counts.action_tasks,
        counts.modifier_payloads,
        counts.instances,
    ]
    .contains(&0)
    {
        return Err("original interaction oracle omitted a required positive witness".into());
    }
    print_line(&format!(
        "Interaction source oracle (MarkersOnly): {} physical owners, {} components, {} condition members, {} action slots, {} additional action members, {} modifier payloads, {} weak instance targets",
        owners,
        counts.components,
        counts.condition_members,
        counts.action_tasks,
        counts.action_members,
        counts.modifier_payloads,
        counts.instances,
    ));
    Ok(())
}

fn compare_owner(
    record: &Record<'_>,
    tree: &RecordTree<'_>,
    mut output: impl Iterator<Item = TestResult<Value>>,
    comparison: &mut comparison::Comparison,
) -> TestResult {
    let Some(Original::Array(components)) = tree.field(COMPONENTS) else {
        return Err("nominated owner's original interaction Components".into());
    };
    for (slot, raw) in components.iter().enumerate() {
        let Original::Struct(source) = raw else {
            continue;
        };
        if !matches!(
            source.type_name(),
            INTERACTABLE | MACHINE | KIOSK | CARRYABLE
        ) {
            continue;
        }
        let row = output
            .next()
            .ok_or("missing original interaction component slot")??;
        let encrypted = comparison.fields.0;
        original_arena::equivalent(
            cell(&row, "ownerGuid")?,
            record.guid().to_string(),
            encrypted,
        )?;
        original_arena::equivalent(cell(&row, "ownerRecordIndex")?, record.index(), encrypted)?;
        original_arena::equivalent(
            cell(&row, "componentOrdinal")?,
            u32::try_from(slot)?,
            encrypted,
        )?;
        original_arena::equivalent(cell(&row, "sourceType")?, source.type_name(), encrypted)?;
        if matches!(source.type_name(), INTERACTABLE | MACHINE) {
            comparison.component(source, &row).map_err(|error| {
                format!(
                    "interaction original Record {} component {slot}: {error}",
                    record.index()
                )
            })?;
        }
    }
    if output.next().transpose()?.is_some() {
        return Err("additional or repeated interaction component slot".into());
    }
    Ok(())
}

fn original_component<'row, 'source>(
    tree: &'row RecordTree<'source>,
    slot: usize,
) -> TestResult<(&'row Original<'source>, &'row StructValue<'source>)> {
    let Some(Original::Array(components)) = tree.field(COMPONENTS) else {
        return Err("original interaction Components".into());
    };
    let Some(original @ Original::Struct(component)) = components.get(slot) else {
        return Err("original interaction component slot".into());
    };
    Ok((original, component))
}
