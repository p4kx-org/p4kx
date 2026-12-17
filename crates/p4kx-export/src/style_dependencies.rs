// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_extraction::SourcedValue;

use super::super::canvas_styles::{CanvasStyles, Slots};
use super::style_rules::{StyleEntry, StyleGroup};
use super::ui_styles::{EXTERNAL, UiStyle};
use crate::catalog_v3::catalog_unit_source::UnitSource;
use crate::source_value_catalog::{SourcePayload, SourceRecordReference};

#[derive(Default)]
pub(super) struct StyleDependencies {
    pub(super) styles: BTreeSet<u32>,
    pub(super) colors: BTreeSet<u32>,
}

fn present<T>(slots: &Slots<T>) -> impl Iterator<Item = &T> {
    slots
        .value()
        .into_iter()
        .flatten()
        .filter_map(SourcedValue::value)
}

impl StyleDependencies {
    pub(super) fn include_canvas(&mut self, canvas: &CanvasStyles<'_>) {
        self.style(canvas.style());
        if let Some(defaults) = canvas.default_styles().value() {
            self.group(defaults);
        }
        for brand in present(canvas.brand_styles()) {
            self.style(brand.brand_identifier());
            self.group(brand.styles());
        }
        self.entries(canvas.embedded_styles());
        for widget in present(canvas.scene()).chain(present(canvas.library())) {
            self.entries(widget.inline_styles());
        }
    }

    pub(super) fn include_style(&mut self, style: &UiStyle<'_>) {
        self.entries(style.entries());
        self.external_colors(style.color_styles());
        self.external_colors(style.text_field_modifiers());
    }

    fn style(&mut self, link: &SourcedValue<Box<SourceRecordReference<'_>>>) {
        if let Some(index) = link.value().and_then(|target| target.resolved_index()) {
            self.styles.insert(index);
        }
    }

    fn group(&mut self, group: &StyleGroup<'_>) {
        self.style(group.shared_styles());
        self.entries(group.entries());
    }

    fn entries(&mut self, entries: &Slots<StyleEntry<'_>>) {
        for entry in present(entries) {
            self.external_colors(entry.modifiers());
            self.external_colors(entry.transitions());
        }
    }

    fn external_colors(&mut self, slots: &Slots<UnitSource<'_>>) {
        for unit in present(slots) {
            for node in unit.additional_fields().values() {
                if let Some(SourcePayload::RecordReference { value }) = node.value().value()
                    && value.target_type().value() == Some(&EXTERNAL)
                    && let Some(index) = value.resolved_index()
                {
                    self.colors.insert(index);
                }
            }
        }
    }
}
