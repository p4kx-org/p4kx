// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use serde::Deserialize;
use serde_json::Value;

use super::{
    PlacementTable, RetainedOriginClosure, RetainedOriginProjection, RowDigest, TestResult,
};

impl PlacementTable {
    fn at(path: &str) -> Option<Self> {
        match path {
            "/placements/resourceNetworkNodes" => Some(Self::Nodes),
            "/placements/resourceNetworkLinkBindings" => Some(Self::Links),
            "/placements/roomAssociationBindings" => Some(Self::Rooms),
            _ => None,
        }
    }
}

impl<'scope> RetainedOriginProjection<'scope> {
    pub(in super::super) fn for_rows(
        path: &str,
        rows: RowDigest,
        origins: &'scope RetainedOriginClosure,
    ) -> Self {
        path.strip_suffix("/rows")
            .and_then(PlacementTable::at)
            .map_or(Self::Rows(rows, origins), |table| {
                Self::Placements(rows, origins, table)
            })
    }
}

impl RetainedOriginClosure {
    pub(in super::super) fn record_table_row(
        &self,
        path: &str,
        row: &Value,
        nonlocalized: bool,
    ) -> TestResult {
        PlacementTable::at(path).map_or_else(
            || self.record_scoped_row(row, nonlocalized),
            |table| self.record_placement(table, row, nonlocalized),
        )
    }

    pub(super) fn record_placement(
        &self,
        table: PlacementTable,
        row: &Value,
        nonlocalized: bool,
    ) -> TestResult {
        let endpoints: &[&str] = match table {
            PlacementTable::Nodes => {
                if is_empty_port(row) {
                    return self.topology.borrow_mut().require_endpoint(row);
                }
                return self.record_scoped_row(row, nonlocalized).map_err(|error| {
                    format!("network node at {}: {error}", row["position"]).into()
                });
            }
            PlacementTable::Links => &["port1", "port2"],
            PlacementTable::Rooms => &["port"],
        };
        self.record_scoped_row(row, nonlocalized)?;
        let context = Position::read(&row["context"])?;
        for field in endpoints {
            self.topology.borrow_mut().bind(&context, &row[*field])?;
        }
        Ok(())
    }
}

fn is_empty_port(row: &Value) -> bool {
    row.as_object().is_some_and(|fields| fields.len() == 6)
        && row.get("position").is_some()
        && row.get("originalPort").is_some()
        && row.get("attachedItem").is_some_and(Value::is_null)
        && row.get("vehicleBoundary").is_some_and(Value::is_null)
        && row["resourceComponents"]
            .as_array()
            .is_some_and(Vec::is_empty)
        && row["fuseEvidence"] == "unestablished"
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Position {
    loadout_record_index: u32,
    port_ordinals: Vec<u32>,
}

impl Position {
    fn read(value: &Value) -> TestResult<Self> {
        if !value.is_object() {
            return Err("expected a network position".into());
        }
        Ok(Self::deserialize(value)?)
    }
}

#[derive(Debug, Deserialize, Eq, Hash, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct PhysicalPort {
    owner_record_index: u32,
    component_ordinal: u32,
    port_ordinal: u32,
}

#[derive(Debug, Eq, Hash, PartialEq)]
struct Port {
    position: Position,
    original: Option<PhysicalPort>,
}

fn original(value: &Value) -> TestResult<Option<PhysicalPort>> {
    if value.is_null() {
        return Ok(None);
    }
    if !value.is_object() {
        return Err("expected physical port coordinates".into());
    }
    Ok(Some(PhysicalPort::deserialize(value)?))
}

// A bare node has only coordinates. Its contributor belongs to the binding,
// which may occur in either order relative to the node table.
#[derive(Default)]
pub(super) struct TopologyOrigins {
    required: HashSet<Port>,
    bound: HashSet<Port>,
}

impl TopologyOrigins {
    fn require_endpoint(&mut self, row: &Value) -> TestResult {
        let position = Position::read(&row["position"])?;
        if position.port_ordinals.is_empty() {
            return Err("a ship root requires its own contributors".into());
        }
        self.required.insert(Port {
            position,
            original: original(&row["originalPort"])?,
        });
        Ok(())
    }

    fn bind(&mut self, context: &Position, endpoint: &Value) -> TestResult {
        if endpoint["state"] != "present"
            || !endpoint["sourceUsesRefs"].as_array().is_some_and(|ids| {
                !ids.is_empty()
                    && ids
                        .iter()
                        .all(|id| id.as_str().is_some_and(|s| !s.is_empty()))
            })
        {
            return Ok(());
        }
        let value = &endpoint["value"];
        let candidates = match value["state"].as_str() {
            Some("resolved") => std::slice::from_ref(&value["candidate"]),
            Some("ambiguous" | "unavailable") => value["candidates"]
                .as_array()
                .ok_or("expected topology endpoint candidates")?
                .as_slice(),
            _ => return Ok(()),
        };
        for candidate in candidates {
            let ordinal = candidate
                .get("loadoutPortOrdinal")
                .ok_or("missing placement ordinal")?;
            if ordinal.is_null() {
                continue;
            }
            let mut position = context.clone();
            position.port_ordinals.push(u32::deserialize(ordinal)?);
            self.bound.insert(Port {
                position,
                original: original(
                    candidate
                        .get("physicalPort")
                        .ok_or("missing physical port")?,
                )?,
            });
        }
        Ok(())
    }

    pub(super) fn verify(&self) -> TestResult {
        if let Some(port) = self.required.difference(&self.bound).next() {
            return Err(format!("no sourced endpoint for empty network port {port:?}").into());
        }
        Ok(())
    }
}
