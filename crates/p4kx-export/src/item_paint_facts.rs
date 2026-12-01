// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{FieldOrigin, SourceValueState, SourcedValue};

use crate::catalog_v3::catalog_item_components::item_definition::ItemAttachmentPresentation;

/// Paint matching inputs from the selected original attachment presentation.
#[derive(Debug, Default)]
pub(crate) struct ItemPaintFacts<'source> {
    pub(crate) item_type: Option<&'source str>,
    pub(crate) tags: Vec<&'source str>,
    pub(crate) required_tags: Vec<&'source str>,
    pub(crate) source_set_complete: bool,
    pub(crate) original: Option<FieldOrigin>,
}

impl<'source> ItemPaintFacts<'source> {
    pub(super) fn read(value: Option<&ItemAttachmentPresentation<'source>>) -> Self {
        let Some(value) = value else {
            return Self {
                source_set_complete: true,
                ..Self::default()
            };
        };
        let item_type = value
            .item_type()
            .value()
            .copied()
            .filter(|value| !value.is_empty());
        let tags = words(value.tags().value().copied());
        let mut source_set_complete = read_cell(value.item_type());
        let required_tags = if item_type.is_some_and(crate::paint::is_paint_type) {
            source_set_complete &= read_cell(value.tags()) && read_cell(value.required_tags());
            words(value.required_tags().value().copied())
        } else {
            Vec::new()
        };
        Self {
            item_type,
            tags,
            required_tags,
            source_set_complete,
            original: None,
        }
    }
}

pub(super) fn read_cell<T>(value: &SourcedValue<T>) -> bool {
    value.origin().source_set_complete()
        && matches!(
            value.state(),
            SourceValueState::Present | SourceValueState::Absent | SourceValueState::Null
        )
}

fn words(value: Option<&str>) -> Vec<&str> {
    value.map_or_default(|tags| tags.split_whitespace().collect())
}
