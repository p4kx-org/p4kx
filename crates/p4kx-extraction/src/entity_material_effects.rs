// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io;

use p4kx_dataforge::{
    DataForge, DataForgeError, Guid, JsonLayout, Record, RecordJson, RecordJsonStep, RecordTree,
    StructValue, TreeBuilder, Value,
};
use serde_json::Value as JsonValue;
use thiserror::Error;

use crate::{
    DataForgeEntry, DataForgeOrigin, EvidenceStatus, FieldOrigins, InputScope, SourceInventory,
    SourceUses,
};

use super::record_subtree_origins::{self, Capture};

const ENTITY: &str = "EntityClassDefinition";
const EFFECTS: &str = "SEntityComponentEffects";

/// Ordered material-effect groups of one original Entity and their physical value origins.
#[derive(Debug)]
#[non_exhaustive]
pub struct EntityMaterialEffects {
    /// The physical Entity Record index.
    pub record_index: u32,
    /// The authored Entity GUID.
    pub guid: Guid,
    /// Material effects at their original component slots.
    pub components: Vec<EntityMaterialEffectsComponent>,
    /// Shared physical inputs referenced by the component fields.
    pub provenance: SourceInventory,
}

/// Material-effect declarations without a source or dependency assessment.
#[derive(Debug)]
#[non_exhaustive]
pub struct EntityMaterialEffectValues {
    /// Physical Entity Record index.
    pub record_index: u32,
    /// Authored Entity GUID.
    pub guid: Guid,
    /// Material effects at their original component slots.
    pub components: Vec<EntityMaterialEffectsComponent<EvidenceStatus>>,
    /// Source and dependency assessment status, including empty selections.
    pub evidence: EvidenceStatus,
}

/// The complete authored material-effects value of a component.
#[derive(Debug)]
#[non_exhaustive]
pub struct EntityMaterialEffectsComponent<Origins = FieldOrigins> {
    /// Original zero-based position in the Entity's Components array.
    pub component: usize,
    /// Original declared component type.
    pub source_type: String,
    /// Canonical Record JSON value with original order, nulls, and read errors.
    pub declaration: JsonValue,
    /// Sources relative to `declaration` or the explicit unassessed status.
    pub field_origins: Origins,
}

/// An Entity source or its authored effect declarations could not be observed.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum EntityMaterialEffectsError {
    /// The authenticated DataForge bytes do not own this Record.
    #[error("the DataForge input or Entity record identity differs")]
    Identity,
    /// The original Entity Record could not be read.
    #[error(transparent)]
    Record(#[from] DataForgeError),
    /// The selected declaration or its field evidence could not be emitted.
    #[error(transparent)]
    Read(#[from] io::Error),
    /// The canonical Record JSON value could not be read.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// The source inventory could not be registered.
    #[error(transparent)]
    Evidence(#[from] crate::SourceEvidenceError),
}

impl EntityMaterialEffects {
    /// Reads the material-effect declarations bound to an exact original Entity.
    ///
    /// # Errors
    /// Returns a mismatched identity, original record-layout or evidence error.
    pub fn read(
        entry: &DataForgeEntry,
        forge: &DataForge<'_>,
        record_index: u32,
        guid: Guid,
    ) -> Result<Self, EntityMaterialEffectsError> {
        let (origin, record) = entity(entry, forge, record_index, guid)?;
        let positioned = TreeBuilder::new().build_positioned(&record)?;
        let uses = SourceUses::with_compact_use_refs();
        let (input, complete) = record_subtree_origins::bound_source(origin);
        let scope = uses.observe(input, InputScope::Payload)?;
        let components = components(positioned.tree(), |writer, selected, bytes| {
            let mut capture = Capture::new(&uses, &scope, complete, record_index, selected.owner)?;
            writer.write_observed_value(&positioned, &selected.steps()?, bytes, &mut capture)?;
            Ok(capture.fields)
        })?;
        Ok(Self {
            record_index,
            guid,
            components,
            provenance: uses.freeze()?,
        })
    }

    /// Reads the same ordered declarations without recording field locations or dependencies.
    ///
    /// # Errors
    /// Returns an identity, record-layout or canonical value error as in [`Self::read`].
    pub fn read_values(
        entry: &DataForgeEntry,
        forge: &DataForge<'_>,
        record_index: u32,
        guid: Guid,
    ) -> Result<EntityMaterialEffectValues, EntityMaterialEffectsError> {
        let (_, record) = entity(entry, forge, record_index, guid)?;
        let tree = TreeBuilder::new().build(&record)?;
        let components = components(&tree, |writer, selected, bytes| {
            writer.write_value(selected.value, bytes)?;
            Ok(EvidenceStatus::Unassessed)
        })?;
        Ok(EntityMaterialEffectValues {
            record_index,
            guid,
            components,
            evidence: EvidenceStatus::Unassessed,
        })
    }
}

fn entity<'entry, 'forge>(
    entry: &'entry DataForgeEntry,
    forge: &'forge DataForge<'_>,
    index: u32,
    guid: Guid,
) -> Result<(&'entry DataForgeOrigin, Record<'forge>), EntityMaterialEffectsError> {
    let origin = entry
        .origin_of(forge)
        .ok_or(EntityMaterialEffectsError::Identity)?;
    let record = forge
        .record(index)
        .filter(|record| record.guid() == guid)
        .ok_or(EntityMaterialEffectsError::Identity)?;
    if record.type_name()? != ENTITY {
        return Err(EntityMaterialEffectsError::Identity);
    }
    Ok((origin, record))
}

struct Declaration<'tree, 'source> {
    owner: u32,
    components: usize,
    component: usize,
    effects: usize,
    material: usize,
    value: &'tree Value<'source>,
}

impl Declaration<'_, '_> {
    fn steps(&self) -> io::Result<[RecordJsonStep; 4]> {
        let ordinal = u32::try_from(self.component).map_err(io::Error::other)?;
        Ok([
            RecordJsonStep::Field(self.components),
            RecordJsonStep::Element(ordinal),
            RecordJsonStep::Field(self.effects),
            RecordJsonStep::Field(self.material),
        ])
    }
}

fn components<Origins>(
    tree: &RecordTree<'_>,
    mut write: impl FnMut(
        &mut RecordJson,
        Declaration<'_, '_>,
        &mut Vec<u8>,
    ) -> Result<Origins, EntityMaterialEffectsError>,
) -> Result<Vec<EntityMaterialEffectsComponent<Origins>>, EntityMaterialEffectsError> {
    let mut result = Vec::new();
    let Some((components, Value::Array(items))) = field(tree.root(), "Components") else {
        return Ok(result);
    };
    let mut writer = RecordJson::new(JsonLayout::Compact);
    let mut bytes = Vec::new();
    for (component, item) in items.iter().enumerate() {
        let Value::Struct(structure) = item else {
            continue;
        };
        if structure.type_name() != EFFECTS {
            continue;
        }
        let Some((effects, Value::Struct(group))) = field(structure, "entityEffects") else {
            continue;
        };
        let Some((material, value)) = field(group, "materialEffects") else {
            continue;
        };
        let selected = Declaration {
            owner: structure.struct_index(),
            components,
            component,
            effects,
            material,
            value,
        };
        bytes.clear();
        let field_origins = write(&mut writer, selected, &mut bytes)?;
        result.push(EntityMaterialEffectsComponent {
            component,
            source_type: structure.type_name().to_owned(),
            declaration: serde_json::from_slice(&bytes)?,
            field_origins,
        });
    }
    Ok(result)
}

fn field<'tree, 'source>(
    structure: &'tree StructValue<'source>,
    name: &str,
) -> Option<(usize, &'tree Value<'source>)> {
    structure
        .fields()
        .iter()
        .enumerate()
        .find(|(_, field)| field.name() == name)
        .map(|(index, field)| (index, field.value()))
}
