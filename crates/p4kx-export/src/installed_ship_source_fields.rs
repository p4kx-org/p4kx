// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{SourceInventory, SourceLocation, SourceValueState};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::contract::Ship;
use crate::record_header_field::RecordHeaderField;

use super::super::verify::{ContributionSet, Graph};
use super::{TestResult, wire};

pub(super) struct Wire {
    header: Value,
    values: [(&'static str, Value); 20],
}

impl Wire {
    pub(super) fn read(row: &Ship<'_>, public: Value, protected: Value) -> TestResult<Self> {
        Ok(Self {
            header: wire(&row.header)?,
            values: [
                ("name", wire(&row.name)?),
                ("description", wire(&row.description)?),
                ("role", wire(&row.role)?),
                ("career", wire(&row.career)?),
                ("crewSize", wire(&row.crew_size)?),
                ("vehicleManufacturer", wire(&row.vehicle_manufacturer)?),
                (
                    "attachmentManufacturer",
                    wire(&row.attachment_manufacturer)?,
                ),
                ("vehicleDefinition", wire(&row.vehicle_definition)?),
                ("vehicleKind", wire(&row.vehicle_kind)?),
                ("size", wire(&row.size)?),
                ("mass", wire(&row.mass)?),
                ("massBasis", wire(&row.mass_basis)?),
                ("hullHealth", wire(&row.hull_health)?),
                ("runningGear", wire(&row.running_gear)?),
                ("runningGearOrigins", wire(&row.running_gear_origins)?),
                ("insurance", wire(&row.insurance)?),
                ("playability", wire(&row.playability)?),
                ("playabilityInputs", wire(&row.playability_inputs)?),
                ("publicNames", public),
                ("gameTexts", protected),
            ],
        })
    }

    pub(super) fn compare_markers(&self, producer: &Self) -> TestResult {
        let mut header = producer.header.clone();
        crate::marker_projection::project_full_value(&mut header)?;
        if self.header != header {
            return Err("Ship SDK header differs from the scoped producer".into());
        }
        for ((name, actual), (_, expected)) in self.values.iter().zip(&producer.values) {
            let mut projected = expected.clone();
            crate::marker_projection::project_full_value(&mut projected)?;
            if actual != &projected {
                return Err(format!("Ship SDK {name} differs from the scoped producer").into());
            }
        }
        Ok(())
    }

    pub(super) fn verify(&self, graph: &Graph<'_>, index: u32) -> TestResult<usize> {
        graph.header(
            &self.header,
            "recordIndex",
            index,
            RecordHeaderField::RecordIndex,
        )?;
        graph.header(&self.header, "guid", index, RecordHeaderField::Guid)?;
        graph.header(
            &self.header,
            "sourceType",
            index,
            RecordHeaderField::SourceType,
        )?;
        let policy = ContributionSet::Retained;
        let mut count = graph.walk_cells(&self.header, policy)?;
        for (_, value) in &self.values {
            count += graph.walk_cells(value, policy)?;
        }
        Ok(count)
    }

    pub(super) fn metrics(
        &self,
        inventory: &SourceInventory,
        index: u32,
    ) -> TestResult<[Metric; 3]> {
        let read = |name| -> TestResult<Metric> {
            let value = self
                .values
                .iter()
                .find(|(field, _)| *field == name)
                .map(|(_, value)| value)
                .ok_or("the retained Ship is missing its original metric")?;
            metric(name, value, inventory, index)
        };
        Ok([read("mass")?, read("massBasis")?, read("hullHealth")?])
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Metric {
    name: &'static str,
    state: SourceValueState,
    source_set_complete: bool,
    contains_encrypted_source: Option<bool>,
    immediate_uses: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct MetricEvidence<'row> {
    state: SourceValueState,
    source_set_complete: bool,
    contains_encrypted_source: Option<bool>,
    #[serde(borrow)]
    source_uses_refs: Vec<&'row str>,
}

fn metric(
    name: &'static str,
    value: &Value,
    inventory: &SourceInventory,
    index: u32,
) -> TestResult<Metric> {
    let origin = MetricEvidence::deserialize(value)?;
    for &id in &origin.source_uses_refs {
        let usage = inventory
            .iter_uses()
            .find(|usage| usage.id().as_str() == id)
            .ok_or("unresolved immediate Ship metric source")?;
        match usage.location() {
            SourceLocation::DataForge { record_index, .. } if *record_index != index => {
                return Err("Ship metric refers to another physical owner".into());
            }
            SourceLocation::Subresource {
                namespace, indices, ..
            } if matches!(
                namespace.as_str(),
                "dataforgeValue" | "dataforgeRecordHeader"
            ) && indices.first().copied() != Some(u64::from(index)) =>
            {
                return Err("Ship metric original coordinate refers to another owner".into());
            }
            _ => {}
        }
    }
    Ok(Metric {
        name,
        state: origin.state,
        source_set_complete: origin.source_set_complete,
        contains_encrypted_source: origin.contains_encrypted_source,
        immediate_uses: origin.source_uses_refs.len(),
    })
}
