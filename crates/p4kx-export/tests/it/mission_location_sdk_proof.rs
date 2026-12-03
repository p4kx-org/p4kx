// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{ResourceFloat32, SourceRecordReference};
use p4kx_extraction::{ProvenanceMode, SourceEncryptionState, SourceInventory, SourcedValue};
use serde::Serialize;
use serde_json::{Value, json};

use super::TestResult;

#[derive(Default)]
pub(super) struct View {
    pub(super) cells: usize,
}

impl View {
    pub(super) fn cell<T>(
        &mut self,
        cell: &SourcedValue<T>,
        project: impl FnOnce(&mut Self, &T) -> TestResult<Value>,
    ) -> TestResult<Value> {
        assert_eq!(
            cell.origin().provenance_mode(),
            ProvenanceMode::MarkersOnly,
            "each typed SDK cell uses the marker profile"
        );
        assert_eq!(
            cell.origin().source_uses_refs(),
            [],
            "marker cells have no uses"
        );
        self.cells += 1;
        let value = match cell.value() {
            Some(value) => project(self, value)?,
            None => Value::Null,
        };
        Ok(json!({
            "state": cell.state(), "value": value,
            "containsEncryptedSource": cell.origin().contains_encrypted_source(),
        }))
    }

    pub(super) fn scalar<T: Serialize>(&mut self, value: &SourcedValue<T>) -> TestResult<Value> {
        self.cell(value, |_, value| Ok(serde_json::to_value(value)?))
    }

    pub(super) fn sequence<T>(
        &mut self,
        cell: &SourcedValue<Vec<SourcedValue<T>>>,
        project: impl Fn(&mut Self, &T) -> TestResult<Value>,
    ) -> TestResult<Value> {
        self.cell(cell, |view, rows| {
            rows.iter()
                .map(|row| view.cell(row, &project))
                .collect::<TestResult<Vec<_>>>()
                .map(Value::Array)
        })
    }

    pub(super) fn reference(&mut self, value: &SourceRecordReference<'_>) -> TestResult<Value> {
        let guid = value.guid();
        Ok(json!({
            "guid": self.cell(&guid, |_, guid| Ok(json!(guid.to_string())))?,
            "targetRecordIndex": self.scalar(value.target_record_index())?,
            "recordPath": self.scalar(value.record_path())?,
            "targetType": self.scalar(value.target_type())?,
            "status": value.status(),
        }))
    }

    pub(super) fn float(&mut self, value: &SourcedValue<ResourceFloat32>) -> TestResult<Value> {
        self.cell(value, |_, value| {
            Ok(json!({
                "rawBits": format!("{:08x}", value.raw_bits()), "finite": value.finite(),
            }))
        })
    }
}

pub(super) fn verify_full_origins(value: &Value, inventory: &SourceInventory) -> TestResult {
    if let Some(references) = value.get("sourceUsesRefs").and_then(Value::as_array) {
        verify_full_cell(value, references, inventory)?;
    }
    match value {
        Value::Array(children) => {
            for child in children {
                verify_full_origins(child, inventory)?;
            }
        }
        Value::Object(children) => {
            for child in children.values() {
                verify_full_origins(child, inventory)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn verify_full_cell(cell: &Value, references: &[Value], inventory: &SourceInventory) -> TestResult {
    let mut encrypted = false;
    let mut unknown = !cell["sourceSetComplete"].as_bool().ok_or("completeness")?;
    for reference in references {
        let id = reference.as_str().ok_or("physical use ID")?;
        let used = inventory
            .iter_uses()
            .find(|used| used.id().as_str() == id)
            .ok_or("Full Catalog use must resolve")?;
        let source = inventory
            .iter_sources()
            .find(|source| source.id() == used.source())
            .ok_or("use must resolve to its physical source")?;
        for ancestor in source.ancestors() {
            assert!(
                inventory
                    .iter_sources()
                    .any(|source| source.id() == ancestor),
                "physical source ancestry stays in the same Full Catalog"
            );
        }
        match used.effective_encryption() {
            SourceEncryptionState::Encrypted => encrypted = true,
            SourceEncryptionState::Unencrypted => {}
            _ => unknown = true,
        }
    }
    let expected = if encrypted {
        Some(true)
    } else if unknown {
        None
    } else {
        Some(false)
    };
    assert_eq!(
        cell["containsEncryptedSource"],
        json!(expected),
        "each Full Catalog datum preserves the actual contributor encryption state"
    );
    Ok(())
}
