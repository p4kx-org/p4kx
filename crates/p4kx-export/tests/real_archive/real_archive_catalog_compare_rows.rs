// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fmt;

use p4kx_extraction::ProvenanceMode;
use serde::Deserialize;
use serde::de::{DeserializeSeed, Deserializer, Error, IgnoredAny, SeqAccess, Visitor};
use serde_json::Value;

use super::Table;
use super::loadout_census::{LoadoutRows, OwnerRows};
use super::retained_origins::RetainedOriginClosure;
use super::selected_origins::SelectedOrigins;
use super::selected_ships::SelectedShipIdentities;
use super::selected_texts::SelectedTexts;
use super::ship_fleet::ShipRows;
use super::stream_parity::{
    LootDocumentProjection, MissionDispositionRows, MissionRows, MissionUses, RowDigest,
    ShipLoadoutRows, StreamOrigins,
};
use crate::real_archive_catalog_size::replay::bindings::check_catalog_selection;
use crate::real_archive_mining_sdk_parity::MiningRows;

#[path = "real_archive_catalog_ship_row.rs"]
pub(super) mod ship_row;

#[derive(Clone, Copy)]
pub(super) enum Projection<'scope> {
    CompleteSelection,
    MiningRows(MiningRows<'scope>),
    CanonicalShips(ShipRows<'scope>),
    ShipIdentities(SelectedShipIdentities),
    Rows(ComparedRows<'scope>),
    Origins(SelectedOrigins<'scope>),
    ScopedTexts(SelectedTexts<'scope>),
    CompleteTexts(&'scope super::complete_texts::DomainRows),
    StreamRows(RowDigest),
    NpcSpawnRows(RowDigest, &'scope RetainedOriginClosure),
    ShipLoadoutRows(ShipLoadoutRows),
    LoadoutOwners(OwnerRows<'scope>),
    LoadoutCensus(LoadoutRows<'scope>),
    StreamOrigins(StreamOrigins<'scope>),
    MissionPropertySets(RowDigest, &'scope RetainedOriginClosure),
    MissionDispositions(MissionDispositionRows),
    MissionRows(MissionRows<'scope>),
    MissionUses(MissionUses<'scope>),
    LootDocuments(LootDocumentProjection<'scope>),
    RetainedOrigins(super::retained_origins::RetainedOriginProjection<'scope>),
}

impl<'de> DeserializeSeed<'de> for Projection<'_> {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        match self {
            Self::CompleteSelection => {
                let value = Value::deserialize(deserializer)?;
                check_catalog_selection(&value).map_err(D::Error::custom)?;
                Ok(value)
            }
            Self::MiningRows(rows) => rows.deserialize(deserializer),
            Self::CanonicalShips(ships) => ships.deserialize(deserializer),
            Self::ShipIdentities(ships) => ships.deserialize(deserializer),
            Self::Rows(rows) => rows.deserialize(deserializer),
            Self::Origins(origins) => origins.deserialize(deserializer),
            Self::ScopedTexts(texts) => texts.deserialize(deserializer),
            Self::CompleteTexts(texts) => texts.deserialize(deserializer),
            Self::StreamRows(rows) => rows.deserialize(deserializer),
            Self::NpcSpawnRows(rows, origins) => rows.read_with_witness(deserializer, |row| {
                // Only embedded names carry source uses in a canonical NPC pool.
                let mut names = row
                    .get("groups")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|group| group.get("options").and_then(Value::as_array))
                    .flatten()
                    .filter_map(|option| option.get("embeddedName"));
                if names.any(|name| !name.is_null()) {
                    origins.record_row(row)?;
                }
                Ok(())
            }),
            Self::ShipLoadoutRows(roots) => roots.deserialize(deserializer),
            Self::LoadoutOwners(rows) => rows.deserialize(deserializer),
            Self::LoadoutCensus(rows) => rows.deserialize(deserializer),
            Self::StreamOrigins(origins) => origins.deserialize(deserializer),
            Self::MissionPropertySets(rows, origins) => {
                rows.read_with_witness(deserializer, |row| {
                    let properties = row
                        .get("properties")
                        .and_then(Value::as_array)
                        .ok_or("mission property set lacks its declaration array")?;
                    for (index, property) in properties.iter().enumerate() {
                        if !property.is_null() {
                            origins.record_row(property).map_err(|error| {
                                format!("mission property set declaration {index}: {error}")
                            })?;
                        }
                    }
                    Ok(())
                })
            }
            Self::MissionDispositions(kinds) => kinds.deserialize(deserializer),
            Self::MissionRows(rows) => rows.deserialize(deserializer),
            Self::MissionUses(uses) => uses.deserialize(deserializer),
            Self::LootDocuments(loot) => loot.deserialize(deserializer),
            Self::RetainedOrigins(proof) => proof.deserialize(deserializer),
        }
    }
}

impl<'scope> From<MiningRows<'scope>> for Projection<'scope> {
    fn from(rows: MiningRows<'scope>) -> Self {
        Self::MiningRows(rows)
    }
}

#[derive(Clone, Copy)]
enum RowAddress<'scope> {
    Table(&'scope str),
    BareArray(&'scope str),
}

impl fmt::Display for RowAddress<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Table(path) => write!(formatter, "{path}/rows"),
            Self::BareArray(path) => formatter.write_str(path),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum RowSelection {
    All,
    PhysicalShip(u32),
    InteriorShip(u32),
    InteriorPlacement(u32),
    StarmapPlacementRecords([u32; 2]),
    NetworkRoot(u32),
    BindingRoot(u32),
    GridContainer(u32),
    ExactOccurrence,
    LoadoutFacilities,
}

fn physical_index<E: Error>(row: &Value, path: &str) -> Result<u32, E> {
    row.pointer(path)
        .and_then(Value::as_u64)
        .and_then(|index| u32::try_from(index).ok())
        .ok_or_else(|| E::custom(format!("invalid physical index at {path}")))
}

impl RowSelection {
    fn includes<E: Error>(self, row: &Value, expected: &[Value]) -> Result<bool, E> {
        match self {
            Self::All => Ok(true),
            Self::PhysicalShip(ship) => ship_row::flight_includes(ship, row),
            Self::InteriorShip(ship) => ship_row::interior_includes(ship, row),
            Self::InteriorPlacement(ship) => ship_row::interior_placement_includes(ship, row),
            Self::NetworkRoot(root) => {
                Ok(physical_index::<E>(row, "/position/loadoutRecordIndex")? == root)
            }
            Self::BindingRoot(root) => {
                Ok(physical_index::<E>(row, "/context/loadoutRecordIndex")? == root)
            }
            Self::GridContainer(index) => {
                if row.pointer("/container/state").and_then(Value::as_str) != Some("present") {
                    return Err(E::custom("a grid has no present physical container"));
                }
                Ok(physical_index::<E>(row, "/container/value/entryIndex")? == index)
            }
            Self::ExactOccurrence => {
                super::placement_scope::matches_occurrence(row, expected).map_err(E::custom)
            }
            Self::StarmapPlacementRecords(indices) => {
                let index = physical_index::<E>(row, "/objectRecordIndex/value")?;
                if row
                    .pointer("/objectRecordIndex/state")
                    .and_then(Value::as_str)
                    != Some("present")
                {
                    return Err(E::custom("a placement has no present Starmap identity"));
                }
                Ok(indices.contains(&index))
            }
            Self::LoadoutFacilities => Ok(ship_row::interior_placement_root::<E>(row)?.is_none()),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct ComparedRows<'scope> {
    address: RowAddress<'scope>,
    expected: &'scope [Value],
    selection: RowSelection,
    provenance_mode: ProvenanceMode,
    retained_origins: Option<&'scope RetainedOriginClosure>,
    nonlocalized_origins: bool,
}

impl Table {
    /// Requires independently retained Full uses to resolve outside localization.
    pub(crate) const fn require_nonlocalized_origins(mut self) -> Self {
        self.nonlocalized_origins = true;
        self
    }
}

impl<'scope> ComparedRows<'scope> {
    pub(super) const fn table(
        dataset: &'scope str,
        expected: &'scope [Value],
        selection: RowSelection,
    ) -> Self {
        Self {
            address: RowAddress::Table(dataset),
            expected,
            selection,
            provenance_mode: ProvenanceMode::Full,
            retained_origins: None,
            nonlocalized_origins: false,
        }
    }

    pub(super) const fn bare_array(
        dataset: &'scope str,
        expected: &'scope [Value],
        selection: RowSelection,
    ) -> Self {
        Self {
            address: RowAddress::BareArray(dataset),
            expected,
            selection,
            provenance_mode: ProvenanceMode::Full,
            retained_origins: None,
            nonlocalized_origins: false,
        }
    }

    pub(super) const fn with_provenance_mode(mut self, mode: ProvenanceMode) -> Self {
        self.provenance_mode = mode;
        self
    }

    pub(super) const fn with_retained_origins(
        mut self,
        origins: Option<&'scope RetainedOriginClosure>,
    ) -> Self {
        self.retained_origins = origins;
        self
    }

    pub(super) const fn with_nonlocalized_origins(mut self, nonlocalized: bool) -> Self {
        self.nonlocalized_origins = nonlocalized;
        self
    }

    fn next_matching_row<'de, A: SeqAccess<'de>>(
        &self,
        sequence: &mut A,
    ) -> Result<Option<Value>, A::Error> {
        while let Some(row) = sequence.next_element::<Value>()? {
            if self.selection.includes::<A::Error>(&row, self.expected)? {
                return Ok(Some(row));
            }
        }
        Ok(None)
    }
}

impl<'de> DeserializeSeed<'de> for ComparedRows<'_> {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for ComparedRows<'_> {
    type Value = Value;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a complete ordered Catalog row array")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut sequence: A) -> Result<Value, A::Error> {
        for (index, expected) in self.expected.iter().enumerate() {
            let mut row = self.next_matching_row(&mut sequence)?.ok_or_else(|| {
                A::Error::custom(format!("missing compared row at {}/{index}", self.address))
            })?;
            if let Some(origins) = self.retained_origins {
                match self.address {
                    RowAddress::Table(path) => {
                        origins.record_table_row(path, &row, self.nonlocalized_origins)
                    }
                    RowAddress::BareArray(_) => {
                        origins.record_scoped_row(&row, self.nonlocalized_origins)
                    }
                }
                .map_err(A::Error::custom)?;
            }
            if self.provenance_mode == ProvenanceMode::MarkersOnly {
                super::project_full_value(&mut row).map_err(|error| {
                    A::Error::custom(format!(
                        "invalid Full catalog origin at {}/{index}: {error}",
                        self.address
                    ))
                })?;
            }
            if let Some(path) = first_difference(expected, &row) {
                return Err(A::Error::custom(format!(
                    "Catalog and SDK payload or provenance differ at {}/{index}{path}",
                    self.address,
                )));
            }
        }
        let has_extra = match self.selection {
            RowSelection::All => sequence.next_element::<IgnoredAny>()?.is_some(),
            RowSelection::PhysicalShip(_)
            | RowSelection::InteriorShip(_)
            | RowSelection::InteriorPlacement(_)
            | RowSelection::NetworkRoot(_)
            | RowSelection::BindingRoot(_)
            | RowSelection::GridContainer(_)
            | RowSelection::ExactOccurrence
            | RowSelection::StarmapPlacementRecords(_)
            | RowSelection::LoadoutFacilities => self.next_matching_row(&mut sequence)?.is_some(),
        };
        if has_extra {
            return Err(A::Error::custom(format!(
                "extra compared row at {}/{}",
                self.address,
                self.expected.len()
            )));
        }
        Ok(Value::from(self.expected.len()))
    }
}

pub(crate) fn first_difference(expected: &Value, actual: &Value) -> Option<String> {
    if expected == actual {
        return None;
    }
    match (expected, actual) {
        (Value::Object(expected), Value::Object(actual)) => {
            for (key, child) in expected {
                match actual.get(key) {
                    Some(actual) => {
                        if let Some(path) = first_difference(child, actual) {
                            return Some(format!("/{key}{path}"));
                        }
                    }
                    None => return Some(format!("/{key}")),
                }
            }
            Some("/additionalKey".into())
        }
        (Value::Array(expected), Value::Array(actual)) if expected.len() == actual.len() => {
            expected
                .iter()
                .zip(actual)
                .enumerate()
                .find_map(|(at, (left, right))| {
                    first_difference(left, right).map(|path| format!("/{at}{path}"))
                })
        }
        _ => Some(String::new()),
    }
}

#[cfg(test)]
#[path = "real_archive_catalog_media_marker_tests.rs"]
mod media_marker_tests;
#[cfg(test)]
#[path = "real_archive_catalog_compare_rows_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "real_archive_catalog_placement_scope_tests.rs"]
mod placement_scope_tests;
