// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use schemars::JsonSchema;
use serde::Serialize;

use super::{
    ContractSummaries, ContractSummary, MissionPropertySet, PropertyReference,
    PropertyReferenceStatus, PropertyValue, ScopedLocation,
};
use crate::guid_text::CatalogGuid;
use crate::mission_property_set::MissionPropertyLevel;

/// One linked override array with its original slots and scoped location filters.
#[derive(Debug, JsonSchema, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ContractLocationSet {
    /// The matching catalog mission property set.
    pub guid: CatalogGuid,
    /// Logical Generator identity, which physical aliases may share.
    pub record_guid: CatalogGuid,
    /// Canonical array path within the Generator.
    pub source_location: String,
    /// The layer declaring the array.
    pub level: MissionPropertyLevel,
    /// Original slot order, including null declarations and other variable types.
    pub properties: Vec<Option<ContractLocationSlot>>,
}

impl ContractLocationSet {
    /// Follows a resolved link to its exact slot in a linked set from the same snapshot.
    /// The selected row supplies the physical owner when equal declarations share a set.
    #[must_use]
    pub fn referenced_slot(
        &self,
        row: &ContractSummary<'_>,
        reference: &PropertyReference,
    ) -> Option<(usize, &ContractLocationSlot)> {
        if !row.property_set_guids.contains(&self.guid)
            || !matches!(reference.status, PropertyReferenceStatus::Resolved)
            || reference.target_record_index != Some(row.source_record_index)
            || reference.record_guid != Some(self.record_guid)
        {
            return None;
        }
        let index = reference
            .location
            .as_deref()?
            .strip_prefix(&self.source_location)?
            .strip_prefix('[')?
            .strip_suffix(']')?;
        if (index.len() > 1 && index.starts_with('0')) || !index.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let index = index.parse::<usize>().ok()?;
        let property = self.properties.get(index)?.as_ref()?;
        (property.variable.as_deref()? == reference.variable.as_deref()?)
            .then_some((index, property))
    }
}

/// The variable identity and any scoped location declaration at one original slot.
#[derive(Debug, JsonSchema, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ContractLocationSlot {
    /// The authored variable name, including an explicit empty string.
    pub variable: Option<String>,
    /// The authored extended text token.
    pub token: Option<String>,
    /// Original value kind, including overrides with a different kind.
    pub value_type: Option<String>,
    /// All scoped filters and cross-variable references when this slot declares a location.
    pub scoped_location: Option<Box<ScopedLocation>>,
}

impl From<MissionPropertySet<'_>> for ContractLocationSet {
    fn from(set: MissionPropertySet<'_>) -> Self {
        let properties = set
            .properties
            .into_iter()
            .map(|slot| {
                slot.map(|property| ContractLocationSlot {
                    variable: property.variable,
                    token: property.token,
                    value_type: property.value_type,
                    scoped_location: match property.value {
                        Some(PropertyValue::ScopedLocation(location)) => Some(location),
                        _ => None,
                    },
                })
            })
            .collect();
        Self {
            guid: set.guid,
            record_guid: set.record_guid,
            source_location: set.source_location,
            level: set.level,
            properties,
        }
    }
}

/// The nearest named Generator override, before any template fallback or runtime evaluation.
#[derive(Debug)]
#[non_exhaustive]
pub enum LocationOverride<'read> {
    /// No Generator layer declares the name.
    NotDeclared,
    /// A required set could not be found in this snapshot.
    MissingSet(CatalogGuid),
    /// Exactly one slot declares the name, including a possible change of value type.
    Unique {
        /// Original layer and array.
        set: &'read ContractLocationSet,
        /// Zero-based slot in the original array.
        slot: usize,
        /// Declaration with any scoped filters.
        property: &'read ContractLocationSlot,
    },
    /// Several declarations in the same nearest layer share the name.
    Ambiguous {
        /// Original layer and array.
        set: &'read ContractLocationSet,
        /// Matching slots in original order.
        slots: Vec<usize>,
    },
}

impl ContractSummaries<'_> {
    /// Resolves a property set link in the snapshot's canonical GUID order.
    #[must_use]
    pub fn location_set(&self, guid: CatalogGuid) -> Option<&ContractLocationSet> {
        find(&self.location_sets, guid)
    }

    /// Searches the sub-contract, parent and handler of a row from this snapshot in order.
    /// A nearer declaration of any type shadows outer layers. Unnamed slots never match.
    #[must_use]
    pub fn location_override(
        &self,
        row: &ContractSummary<'_>,
        variable: &str,
    ) -> LocationOverride<'_> {
        resolve(&self.location_sets, row, variable)
    }
}

impl super::BoardCandidateSnapshot<'_, '_> {
    /// Resolves a property set link in the snapshot's canonical GUID order.
    #[must_use]
    pub fn location_set(&self, guid: CatalogGuid) -> Option<&ContractLocationSet> {
        find(self.location_sets, guid)
    }

    /// Searches the sub-contract, parent and handler of a row from this snapshot in order.
    /// A nearer declaration of any type shadows outer layers. Unnamed slots never match.
    #[must_use]
    pub fn location_override(
        &self,
        row: &ContractSummary<'_>,
        variable: &str,
    ) -> LocationOverride<'_> {
        resolve(self.location_sets, row, variable)
    }
}

fn find(sets: &[ContractLocationSet], guid: CatalogGuid) -> Option<&ContractLocationSet> {
    let index = sets
        .binary_search_by_key(&guid.text(), |set| set.guid.text())
        .ok()?;
    sets.get(index)
}

fn resolve<'read>(
    sets: &'read [ContractLocationSet],
    row: &ContractSummary<'_>,
    variable: &str,
) -> LocationOverride<'read> {
    if variable.is_empty() {
        return LocationOverride::NotDeclared;
    }
    for &guid in row.property_set_guids.iter().rev() {
        let Some(set) = find(sets, guid) else {
            return LocationOverride::MissingSet(guid);
        };
        let mut matches = set
            .properties
            .iter()
            .enumerate()
            .filter_map(|(slot, entry)| {
                let property = entry.as_ref()?;
                (property.variable.as_deref() == Some(variable)).then_some((slot, property))
            });
        let Some((slot, property)) = matches.next() else {
            continue;
        };
        let Some((second, _)) = matches.next() else {
            return LocationOverride::Unique {
                set,
                slot,
                property,
            };
        };
        let mut slots = vec![slot, second];
        slots.extend(matches.map(|(index, _)| index));
        return LocationOverride::Ambiguous { set, slots };
    }
    LocationOverride::NotDeclared
}
