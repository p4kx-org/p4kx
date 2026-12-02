// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, DataForgeEntry, Filter, SourceInventory, SourceLocation, SourceUseRole,
};
use serde_json::Value;

use super::super::variant_parity::{scoped_normal_with_inventory, selected_set};
use crate::real_archive_catalog_table_parity::{Origins, TestResult, first_difference};

pub(super) fn verify(
    archive: &Archive,
    input: &DataForgeEntry,
    filter: &Filter,
    markers: &Value,
    target_index: u32,
) -> TestResult {
    let (summary, normal) =
        scoped_normal_with_inventory(archive, input, filter, super::TABLE, &Origins::default())?;
    let Some([full]) = normal
        .pointer(super::TABLE)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
    else {
        return Err("the scoped producer must emit the exact nominated Item".into());
    };
    let set =
        selected_set(&normal, full)?.ok_or("expected a producer-side shared variant proof")?;
    let mut origins = Origins::default();
    let inventory = summary.source_inventory();
    origins.extend(inventory, std::slice::from_ref(full))?;
    origins.extend(inventory, std::slice::from_ref(set))?;
    if origins.contributing_counts().0 == 0
        || set["sourceUsesRefs"].as_array().is_none_or(Vec::is_empty)
    {
        return Err("the producer's contributing Item references are absent".into());
    }
    let target = full.pointer("/variantOf/value").ok_or("original base")?;
    verify_header(
        inventory,
        &target["targetRecordIndex"],
        target_index,
        "recordIndex",
        SourceUseRole::Selector,
    )?;
    verify_header(
        inventory,
        &target["guid"],
        target_index,
        "guid",
        SourceUseRole::Payload,
    )?;
    let mut expected = full.clone();
    strip_cell_proofs(&mut expected);
    if let Some(path) = first_difference(&expected, markers) {
        return Err(format!("the public Item differs from its Full producer at {path}").into());
    }
    Ok(())
}

fn verify_header(
    inventory: &SourceInventory,
    cell: &Value,
    index: u32,
    field: &str,
    role: SourceUseRole,
) -> TestResult {
    let Some([reference]) = cell["sourceUsesRefs"].as_array().map(Vec::as_slice) else {
        return Err("the original target header must reference one producer use".into());
    };
    let id = reference.as_str().ok_or("expected original use ID")?;
    let mut verified = false;
    inventory.visit_uses(|observed| {
        if observed.id().as_str() == id {
            verified = observed.role() == role
                && matches!(observed.location(), SourceLocation::Subresource { namespace, indices, field: original }
                    if namespace == "dataforgeRecordHeader" && indices.as_slice() == [u64::from(index)] && original == field);
        }
        Ok::<(), std::convert::Infallible>(())
    })?;
    if !verified || cell["sourceSetComplete"].as_bool() != Some(true) {
        return Err(
            "the producer's target evidence differs from the original DataForge header".into(),
        );
    }
    Ok(())
}

fn strip_cell_proofs(value: &mut Value) {
    match value {
        Value::Object(object) => {
            if object.contains_key("state")
                && object.contains_key("value")
                && object.contains_key("containsEncryptedSource")
            {
                for key in [
                    "sourceUsesRefs",
                    "sourceSetComplete",
                    "sourceUseSetRef",
                    "failedSourceUseRefs",
                ] {
                    object.remove(key);
                }
            }
            for child in object.values_mut() {
                strip_cell_proofs(child);
            }
        }
        Value::Array(children) => children.iter_mut().for_each(strip_cell_proofs),
        _ => {}
    }
}
