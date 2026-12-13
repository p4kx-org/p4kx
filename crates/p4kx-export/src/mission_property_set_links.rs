// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Guid, RecordTree, StructValue, Value};

use crate::guid_text::CatalogGuid;
use crate::mission_property_fields as fields;
use crate::mission_property_set_index::MissionPropertySetIndex;
use crate::record_read::ReadError;
use crate::source_fields::FieldCapture;
use crate::spawn_model;

/// Source-only property-set identities within one immutable original Generator.
pub(crate) struct MissionPropertySetLinks<'tree, 'source> {
    tree: &'tree RecordTree<'source>,
    index: MissionPropertySetIndex<'tree, 'source>,
}

impl<'tree, 'source> MissionPropertySetLinks<'tree, 'source> {
    pub(crate) fn new(tree: &'tree RecordTree<'source>) -> Result<Self, ReadError> {
        Ok(Self {
            tree,
            index: MissionPropertySetIndex::new(tree.root())?,
        })
    }

    /// Returns effective authored set identities without projecting property values.
    pub(crate) fn row(
        &self,
        handler: &'tree StructValue<'source>,
        contract: &'tree StructValue<'source>,
        sub: Option<&'tree StructValue<'source>>,
        capture: &dyn FieldCapture<'source>,
    ) -> Result<Vec<CatalogGuid>, ReadError> {
        let handler = fields::parameter(handler, "contractParams", capture)?;
        let contract = fields::parameter(contract, "paramOverrides", capture)?;
        let sub = sub
            .map(|sub| {
                fields::parameter(sub, "paramOverrides", capture).map(|params| params.or(Some(sub)))
            })
            .transpose()?
            .flatten();
        [handler, contract, sub]
            .into_iter()
            .filter_map(|params| self.source(params, capture).transpose())
            .map(|source| source.map(|source| source.guid))
            .collect()
    }

    pub(super) fn source(
        &self,
        parameters: Option<&'tree StructValue<'source>>,
        capture: &dyn FieldCapture<'source>,
    ) -> Result<Option<PropertySetSource<'tree, 'source>>, ReadError> {
        let Some(parameters) = parameters else {
            return Ok(None);
        };
        let Some(overrides) = fields::overrides(parameters, capture)? else {
            return Ok(None);
        };
        let location = self
            .index
            .location(parameters)
            .ok_or("property source is outside its original Record")?;
        let location = if location.is_empty() {
            "propertyOverrides".to_owned()
        } else {
            format!("{location}.propertyOverrides")
        };
        Ok(Some(PropertySetSource {
            guid: identity(self.tree.guid(), &location)?,
            location,
            parameters,
            value: overrides.field,
            values: overrides.values,
        }))
    }
}

pub(super) struct PropertySetSource<'tree, 'source> {
    pub(super) guid: CatalogGuid,
    pub(super) location: String,
    pub(super) parameters: &'tree StructValue<'source>,
    pub(super) value: &'tree Value<'source>,
    pub(super) values: &'tree [Value<'source>],
}

/// Identifies an authored set independently of mutable values and physical aliases.
pub(crate) fn identity(record: Guid, location: &str) -> Result<CatalogGuid, serde_json::Error> {
    spawn_model::content_guid(&("missionPropertySet", CatalogGuid(record), location))
}

#[cfg(test)]
#[path = "mission_property_set_links_tests.rs"]
mod tests;
