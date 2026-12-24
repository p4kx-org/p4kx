// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;

use p4kx_extraction::{RecordTree, SourcedValue, StructValue, Value};

use super::Observed;
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_read::original::OriginalFlowFields;
use crate::paint;
use crate::record_fields::{self, structure, text};
use crate::source_fields::FieldError;
use crate::template_field_capture::TemplateFieldCapture;

pub(super) const COMPONENT: &str = "SAttachableComponentParams";
pub(super) const DEFINITION: &str = "AttachDef";
pub(super) const TYPE: &str = "Type";

pub(crate) fn first<'read, 'source>(
    tree: &'read RecordTree<'source>,
) -> Option<(&'read Value<'source>, &'read StructValue<'source>)> {
    record_fields::component_occurrence(tree, COMPONENT)
}

pub(crate) fn fields<'read, 'source>(
    tree: &'read RecordTree<'source>,
) -> Option<&'read StructValue<'source>> {
    structure(first(tree).map(|(_, fields)| fields), DEFINITION)
}

pub(crate) fn raw_type<'source>(tree: &RecordTree<'source>) -> Option<&'source str> {
    text(fields(tree), TYPE)
}

pub(crate) struct PaintAttachment<'source> {
    pub(crate) item_type: SourcedValue<&'source str>,
    pub(crate) tags: Option<PaintTagCells<'source>>,
}

pub(crate) struct PaintTagCells<'source> {
    pub(crate) tags: SourcedValue<&'source str>,
    pub(crate) required: SourcedValue<&'source str>,
}

/// Reads the selected attachment type and the labels that contribute to Paint compatibility.
pub(crate) fn read_paint<'source>(
    tree: &RecordTree<'source>,
    originals: &OriginalFlowFields<'_, '_, 'source>,
    input: &OriginalCatalogInput<'_, 'source>,
    capture: &TemplateFieldCapture<'_, '_, '_, 'source>,
) -> Result<Option<SourcedValue<PaintAttachment<'source>>>, CatalogError> {
    let Some((value, _)) = first(tree) else {
        return Ok(None);
    };
    let numbers = RefCell::new(Vec::new());
    let source = Observed::new(originals, input, originals.fact(value)?, capture, &numbers);
    let mut notes = Vec::new();
    let attachment = AttachmentDefinition::read(source, &mut notes, |definition, notes| {
        let item_type = definition.item_type(notes)?;
        let tags = if item_type.value().copied().is_some_and(paint::is_paint_type) {
            Some(PaintTagCells {
                tags: definition.tags(notes)?,
                required: definition.required_tags(notes)?,
            })
        } else {
            None
        };
        Ok(PaintAttachment { item_type, tags })
    })?;
    Ok(Some(attachment))
}

pub(super) struct AttachmentDefinition<'reader, 'scope, 'read, 'source> {
    observed: Observed<'reader, 'scope, 'read, 'source>,
}

impl<'reader, 'scope, 'read, 'source> AttachmentDefinition<'reader, 'scope, 'read, 'source> {
    pub(super) const fn from_observed(observed: Observed<'reader, 'scope, 'read, 'source>) -> Self {
        Self { observed }
    }

    pub(super) fn read<T>(
        component: Observed<'reader, 'scope, 'read, 'source>,
        notes: &mut Vec<FieldError>,
        decode: impl FnOnce(&Self, &mut Vec<FieldError>) -> Result<T, CatalogError>,
    ) -> Result<SourcedValue<T>, CatalogError> {
        component.declared_owned(DEFINITION, notes, |observed, notes| {
            decode(&Self::from_observed(observed), notes)
        })
    }

    pub(super) fn item_type(
        &self,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourcedValue<&'source str>, CatalogError> {
        self.observed.borrowed_label(TYPE, notes)
    }

    pub(super) fn tags(
        &self,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourcedValue<&'source str>, CatalogError> {
        self.observed.borrowed_label("Tags", notes)
    }

    pub(super) fn required_tags(
        &self,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourcedValue<&'source str>, CatalogError> {
        self.observed.borrowed_label("RequiredTags", notes)
    }

    pub(super) const fn observed(&self) -> Observed<'reader, 'scope, 'read, 'source> {
        self.observed
    }
}

#[cfg(test)]
#[path = "item_attachment_tests.rs"]
mod tests;
