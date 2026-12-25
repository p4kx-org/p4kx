// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_extraction::{FieldOrigin, SourceValueState, SourcedValue};

use crate::paint;

#[derive(Clone, Copy)]
pub(super) struct PaintLabels<'read, 'source> {
    pub(super) item_type: &'read SourcedValue<&'source str>,
    pub(super) tags: Option<&'read SourcedValue<&'source str>>,
    pub(super) required_tags: Option<&'read SourcedValue<&'source str>>,
}

/// Paint matching inputs from the selected original attachment presentation.
#[derive(Debug, Default)]
pub(crate) struct ItemPaintFacts<'source> {
    pub(crate) item_type: Option<&'source str>,
    pub(crate) tags: Vec<&'source str>,
    pub(crate) required_tags: Vec<&'source str>,
    pub(crate) source_set_complete: bool,
    pub(crate) original: Option<FieldOrigin>,
    pub(crate) appearance: Option<Arc<paint::PaintAppearance>>,
}

impl<'source> ItemPaintFacts<'source> {
    pub(super) fn read(labels: Option<PaintLabels<'_, 'source>>) -> Self {
        let Some(labels) = labels else {
            return Self {
                source_set_complete: true,
                ..Self::default()
            };
        };
        let item_type = labels
            .item_type
            .value()
            .copied()
            .filter(|value| !value.is_empty());
        let mut source_set_complete = read_cell(labels.item_type);
        let (tags, required_tags) = if item_type.is_some_and(paint::is_paint_type) {
            source_set_complete &=
                labels.tags.is_some_and(read_cell) && labels.required_tags.is_some_and(read_cell);
            (
                words(labels.tags.and_then(SourcedValue::value).copied()),
                words(labels.required_tags.and_then(SourcedValue::value).copied()),
            )
        } else {
            (Vec::new(), Vec::new())
        };
        Self {
            item_type,
            tags,
            required_tags,
            source_set_complete,
            original: None,
            appearance: None,
        }
    }
}

pub(super) fn read_cell<T>(value: &SourcedValue<T>) -> bool {
    value.origin().source_set_complete() && readable(value)
}

pub(super) const fn readable<T>(value: &SourcedValue<T>) -> bool {
    matches!(
        value.state(),
        SourceValueState::Present | SourceValueState::Absent | SourceValueState::Null
    )
}

pub(super) fn words(value: Option<&str>) -> Vec<&str> {
    value.map_or_default(|tags| tags.split_whitespace().collect())
}
