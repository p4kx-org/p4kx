// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::{DataForge, Filter};
use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct, TestType};

use crate::crafting::ledger;
use crate::export_ledger::SourceDisposition;
use crate::{crafting_records, crafting_tier};

type TestResult = Result<(), Box<dyn Error>>;

fn record(id: u128, kind: &str, path: &str) -> TestRecord {
    TestRecord::new(
        id,
        kind,
        format!("{kind}.Synthetic"),
        format!("libs/foundry/records/crafting/{path}.xml"),
    )
}

#[test]
fn values_skip_field_inspections_and_notes_without_changing_later_reads() -> TestResult {
    const DISTRIBUTION: &str = "CraftingQualityDistributionRecord";
    const CURVE: &str = "CraftingQualityDistributionUniform";
    let bytes = DataForgeBuilder::new()
        .structure(
            TestStruct::new(DISTRIBUTION)
                .field("qualityDistribution", TestType::Class(CURVE.to_owned())),
        )
        .structure(TestStruct::new(CURVE).field("extra", TestType::Int32))
        .record(record(1, DISTRIBUTION, "qualitydistribution/extra"))
        .build();
    let forge = DataForge::open(&bytes)?;
    let records: Vec<_> = forge.records().collect();
    let values = super::read_values(&records, None, None)?;
    let checked = ledger::read(&forge, None, None, None)?;

    assert_eq!(
        values.data, checked.data,
        "additional declarations keep the curve"
    );
    assert_eq!(
        values.data.quality_distributions.len(),
        1,
        "one readable curve"
    );
    assert_eq!(
        checked.ledger.field_diagnostics.len(),
        1,
        "unknown field note"
    );
    assert_eq!(checked.ledger.field_inspections.len(), 1, "checked body");
    assert_eq!(checked.ledger.sources.len(), 1, "checked selection");
    assert!(
        !checked.ledger.inventories.is_empty(),
        "checked inventories"
    );
    assert!(
        values.ledger.field_diagnostics.is_empty(),
        "no optional notes"
    );
    assert!(values.ledger.field_inspections.is_empty(), "no field walk");
    assert!(values.ledger.sources.is_empty(), "no record accounting");
    assert!(
        values.ledger.inventories.is_empty(),
        "no completeness claim"
    );
    Ok(())
}

fn failed_records() -> Result<Vec<u8>, Box<dyn Error>> {
    const PROPERTY: &str = "CraftingGameplayPropertyDef";
    const QUANTIZATION: &str = "CraftingQualityQuantizationRecord";
    const HEADER: &str = "CraftingGameplayPropertyDef.Header";
    let mut bytes = DataForgeBuilder::new()
        .structure(TestStruct::new(PROPERTY).field("value", TestType::Int32))
        .structure(TestStruct::new(QUANTIZATION))
        .record(TestRecord::new(
            3,
            PROPERTY,
            HEADER,
            "libs/foundry/records/crafting/craftedproperties/header.xml",
        ))
        .record(record(2, PROPERTY, "craftedproperties/body").with_instance_index(u16::MAX))
        .record(record(
            1,
            QUANTIZATION,
            "qualityquantization/synthetic_test",
        ))
        .build();
    let offset = bytes
        .windows(HEADER.len())
        .position(|value| value == HEADER.as_bytes())
        .ok_or("missing fixture header")?;
    bytes[offset] = 0xff;
    Ok(bytes)
}

#[test]
fn values_retain_header_body_and_projection_failures_without_observations() -> TestResult {
    let bytes = failed_records()?;
    let forge = DataForge::open(&bytes)?;
    let records: Vec<_> = forge.records().collect();
    assert!(
        records[0].name().is_err(),
        "the first record has an unreadable name"
    );
    let checked = ledger::read(&forge, None, None, None)?;
    let values = super::read_values(&records, None, None)?;

    assert_eq!(
        checked.data.failures.len(),
        3,
        "header, body and projection failed"
    );
    assert!(
        checked
            .ledger
            .sources
            .iter()
            .any(|source| source.disposition == SourceDisposition::ProjectionFailed),
        "malformed quantization after a successful body read"
    );
    assert_eq!(
        values.data, checked.data,
        "failures keep their reasons and order"
    );
    assert!(
        values.ledger.sources.is_empty(),
        "no skipped or failed observations"
    );
    assert!(
        values.ledger.field_inspections.is_empty(),
        "no projection failure inspection"
    );
    let filter = Filter::new("other");
    let filtered = super::read_values(&records, Some(&filter), None)?;
    let checked = ledger::read(&forge, Some(&filter), None, None)?;
    assert_eq!(
        filtered.data, checked.data,
        "filter preserves failure visibility"
    );
    assert_eq!(
        filtered.data.failures.len(),
        1,
        "projection failure remains visible"
    );
    Ok(())
}

#[test]
fn nested_costs_keep_original_slots_for_catalog_and_commodity_reads() -> TestResult {
    const DEPTH: usize = 32;
    let bytes = ledger::fixtures::blueprint(DEPTH, false);
    let forge = DataForge::open(&bytes)?;
    let tree = forge.record(0).ok_or("nested blueprint")?.tree()?;
    let source = crafting_records::blueprint_source(&tree);
    let checked = crafting_tier::tiers(source, &tree, &mut Vec::new(), None)?;
    let [checked] = checked.as_slice() else {
        return Err("one nested tier".into());
    };
    let values = crafting_tier::values(source, &tree, &mut Vec::new(), None)?;
    assert_eq!(
        values,
        std::slice::from_ref(&checked.tier),
        "same depth-first cost order"
    );
    assert_eq!(
        checked.costs.len(),
        DEPTH + 1,
        "one slot per selection and item"
    );
    assert_eq!(
        checked.costs.len(),
        checked.tier.costs().len(),
        "slots align with semantic costs"
    );
    Ok(())
}
