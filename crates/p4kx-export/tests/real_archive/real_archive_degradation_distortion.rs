// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::EquipmentSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ParsedCatalogQueries, ProvenanceMode,
};
use p4kx_extraction::{
    Archive, DataForgeEntry, RecordTree, SourceEncryption, TreeBuilder, Value as Original,
};
use serde::Serialize;
use serde_json::Value;

use crate::real_archive_catalog_table_parity::wire_row;
use crate::real_archive_item_components::cell;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification::print_line;

#[path = "degradation_distortion_fields.rs"]
mod fields;
#[path = "degradation_distortion_mapping.rs"]
mod mapping;
#[path = "degradation_distortion_selection.rs"]
mod selection;
#[path = "degradation_distortion_oracle_tests.rs"]
mod tests;

use fields::Fields;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
const COMPONENTS: &str = "Components";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Family {
    Degradation,
    Distortion,
}

impl Family {
    const fn source_type(self) -> &'static str {
        match self {
            Self::Degradation => "SDegradationParams",
            Self::Distortion => "SDistortionParams",
        }
    }
}

#[test]
#[ignore = "real Archive: configure the installed Build and pass --ignored"]
fn degradation_and_distortion_match_original_component_and_accumulator_slots() -> TestResult {
    equipment_input::with_archive(|archive| {
        let entry = DataForgeEntry::read(archive)?;
        let forge = entry.open()?;
        let mut trees = TreeBuilder::new();
        let selected = selection::select(&forge, &mut trees)?;
        let session = CatalogQuerySession::from_entry(
            archive,
            &entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?
        .with_provenance_mode(ProvenanceMode::MarkersOnly);
        let parsed = session.parsed(None)?;
        let mut fields = Fields::new(encryption(&entry));
        for index in &selected.owners {
            let record = forge.record(*index).ok_or("original condition owner")?;
            let tree = trees.build(&record)?;
            for family in [Family::Degradation, Family::Distortion] {
                let output = capture(archive, &parsed, *index, family)?;
                compare_owner(&tree, family, &output, &mut fields)?;
            }
        }
        print_line(&format!(
            "Degradation/Distortion source oracle (MarkersOnly): {} physical owners, {} original candidates, {} components, {} accumulator slots, {} curve points, source states={:?}, observed accumulator variants={:?}",
            selected.owners.len(),
            selected.candidates,
            fields.components,
            fields.accumulators,
            fields.curve_points,
            fields.states,
            selected.variants,
        ));
        Ok(())
    })
}

fn encryption(entry: &DataForgeEntry) -> Option<bool> {
    match entry.origin().encryption() {
        SourceEncryption::Encrypted => Some(true),
        SourceEncryption::Unencrypted => Some(false),
        _ => None,
    }
}

fn capture(
    archive: &Archive,
    parsed: &ParsedCatalogQueries<'_>,
    index: u32,
    family: Family,
) -> TestResult<Vec<Value>> {
    let selection = CatalogRecordSelection::RecordIndex(index);
    match family {
        Family::Degradation => parsed.with_degradation(selection, None, |snapshot| {
            snapshot_rows(archive, &snapshot)
        })?,
        Family::Distortion => parsed.with_distortion(selection, None, |snapshot| {
            snapshot_rows(archive, &snapshot)
        })?,
    }
}

fn snapshot_rows<Row: Serialize>(
    archive: &Archive,
    snapshot: &EquipmentSnapshot<'_, Row>,
) -> TestResult<Vec<Value>> {
    let coverage = snapshot.coverage();
    if snapshot.build() != archive.build()
        || !matches!(snapshot.availability(), DatasetAvailability::Available)
        || !snapshot.requested_languages().is_empty()
        || !snapshot.available_languages().is_empty()
        || !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
        || !coverage.incomplete_fields.is_empty()
        || coverage.skipped_leftovers != 0
    {
        return Err("condition SDK Build, source availability or coverage differs".into());
    }
    snapshot.rows().iter().map(wire_row).collect()
}

fn compare_owner(
    tree: &RecordTree<'_>,
    family: Family,
    output: &[Value],
    fields: &mut Fields,
) -> TestResult {
    let Some(Original::Array(components)) = tree.field(COMPONENTS) else {
        return Err("condition original Components array".into());
    };
    let mut output = output.iter();
    for (ordinal, raw) in components.iter().enumerate() {
        let Original::Struct(component) = raw else {
            continue;
        };
        if component.type_name() != family.source_type() {
            continue;
        }
        let row = output
            .next()
            .ok_or("missing original condition component")?;
        fields.expected(cell(row, "ownerGuid")?, tree.guid().to_string())?;
        fields.expected(cell(row, "ownerRecordIndex")?, tree.record_index())?;
        fields.expected(cell(row, "componentOrdinal")?, u32::try_from(ordinal)?)?;
        mapping::component(fields, component, row, family)?;
        fields.components += 1;
    }
    if output.next().is_some() {
        return Err("additional or repeated condition component".into());
    }
    Ok(())
}
