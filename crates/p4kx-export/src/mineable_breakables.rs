// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Project the authored break overrides without reading placements or evaluating a yield.

use p4kx_extraction::{CancelToken, RecordTree, SourcedValue};
use serde::Serialize;

use crate::CatalogError;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_record_reference::CatalogRecordReference;
use crate::catalog_v3::prepared_definition::PreparedDefinition;
use crate::record_observation::RecordObservation;
use crate::source_fields::FieldError;

/// One physical mineable Record, including owners with no breakable component.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct MineableBreakables<'source> {
    /// The original Record identity.
    #[serde(flatten)]
    pub source: CanonicalRecordHeader<'source>,
    /// Number of slots in the original Components array.
    pub component_slots: SourcedValue<u32>,
    /// Each readable breakable component in physical order.
    pub breakables: Vec<MineableBreakable>,
}

/// One authored `BreakableComponentParams` occurrence.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct MineableBreakable {
    /// Zero-based position in the owner's original Components array.
    pub source_position: SourcedValue<u32>,
    /// Raw signed override, including zero.
    pub num_pieces_override: SourcedValue<i32>,
    /// Optional replacement declaration, with its own pointer state.
    pub entity_class_override: SourcedValue<BreakableEntityClass>,
}

/// The replacement declaration selected by the original strong pointer.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct BreakableEntityClass {
    /// Original Reference and physical target resolution when available.
    pub entity_class: SourcedValue<CatalogRecordReference>,
}

pub(crate) fn read<'source>(
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
) -> Result<(MineableBreakables<'source>, Vec<FieldError>), CatalogError> {
    let (prepared, notes) = PreparedDefinition::read_original(
        tree,
        projection.original(),
        admission,
        cancel,
        |source, fields, notes| {
            let mut breakables = Vec::new();
            let component_slots = fields.visit_components(notes, |kind, fields, notes| {
                if kind == "BreakableComponentParams" {
                    let entity_class_override = fields.strong_pointer_family_to(
                        "entityClassOverride",
                        "BreakableEntityClassParams",
                        notes,
                        |declaration, notes| {
                            let entity_class = declaration
                                .record_link_to("entityClass", "EntityClassDefinition", notes)?
                                .map(|link| (*link).into_catalog());
                            Ok(BreakableEntityClass { entity_class })
                        },
                    )?;
                    breakables.push(MineableBreakable {
                        source_position: fields.array_ordinal()?,
                        num_pieces_override: fields.int32("numPiecesOverride", notes)?,
                        entity_class_override,
                    });
                }
                Ok(())
            })?;
            Ok(MineableBreakables {
                source,
                component_slots,
                breakables,
            })
        },
    )?;
    Ok((prepared.into_definition(), notes))
}
