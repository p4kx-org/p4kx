// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

use p4kx_dataforge::{DataForge, Guid, RecordTree, Value, ValueError};

use super::{BrandStyle, Canvas, StyleRef};
use crate::brand_diagnostic::{
    BrandStyleDiagnostic, BrandStyleField, BrandStyleSelection, BrandStyleState,
};
use crate::reader::{as_struct, items};
use crate::style::parse_entries;

/// Each distinct target needs at most one validation per composer.
#[derive(Default)]
pub(super) struct BrandTargets(HashMap<Guid, Result<(), BrandStyleState>>);

impl BrandTargets {
    pub(super) fn read(
        &mut self,
        forge: &DataForge<'_>,
        tree: &RecordTree<'_>,
    ) -> (Vec<BrandStyle>, Vec<BrandStyleDiagnostic>) {
        let mut brands = Vec::new();
        let mut diagnostics = Vec::new();
        for (slot, value) in items(tree.root(), "brandStyles").iter().enumerate() {
            let mut note = |field, target_guid, state| {
                diagnostics.push(BrandStyleDiagnostic {
                    record_index: tree.record_index(),
                    canvas_guid: tree.guid(),
                    slot,
                    field,
                    target_guid,
                    state,
                    selection: BrandStyleSelection::Indeterminate,
                });
            };
            let Some(group) = as_struct(value) else {
                note(BrandStyleField::Slot, None, BrandStyleState::Unreadable);
                continue;
            };
            let mut resolve = |field, value| match self.resolve(forge, value) {
                Ok(style) => Some(style),
                Err((target, state)) => {
                    note(field, target, state);
                    None
                }
            };
            let identifier = group.field("brandIdentifier");
            let field = if identifier.is_some() {
                BrandStyleField::BrandIdentifier
            } else {
                BrandStyleField::Slot
            };
            let style = resolve(field, identifier);
            let shared = match group.field("sharedStyles") {
                None | Some(Value::Null) => None,
                value => resolve(BrandStyleField::SharedStyles, value),
            };
            if let Some(style) = style {
                brands.push(BrandStyle {
                    slot,
                    style,
                    shared,
                    entries: parse_entries(items(group, "entries")).into(),
                });
            }
        }
        (brands, diagnostics)
    }

    fn resolve(
        &mut self,
        forge: &DataForge<'_>,
        value: Option<&Value<'_>>,
    ) -> Result<StyleRef, (Option<Guid>, BrandStyleState)> {
        use BrandStyleState::{Missing, Unreadable};
        let target = match value {
            Some(Value::Reference(reference)) => reference,
            Some(Value::Error(ValueError::DanglingReference { guid })) => {
                return Err((Some(*guid), Missing));
            }
            None | Some(Value::Null) => return Err((None, Missing)),
            _ => return Err((None, Unreadable)),
        };
        let guid = target.guid();
        if target.location().is_some() {
            return Err((Some(guid), Unreadable));
        }
        let result = self.0.entry(guid).or_insert_with(|| validate(forge, guid));
        result.map_err(|state| (Some(guid), state))?;
        Ok(StyleRef {
            guid,
            record_path: target.record_path().to_owned(),
        })
    }
}

fn validate(forge: &DataForge<'_>, guid: Guid) -> Result<(), BrandStyleState> {
    use BrandStyleState::{Ambiguous, Missing, Unreadable};
    let mut matches = forge.records_by_guid(guid);
    let target = matches.next().ok_or(Missing)?;
    if matches.next().is_some() {
        return Err(Ambiguous);
    }
    let tree = target.tree().map_err(|_| Unreadable)?;
    if tree.type_name() != "BuildingBlocks_Style" {
        return Err(Unreadable);
    }
    Ok(())
}

impl Canvas {
    pub(crate) fn report_brands(&self, code: Option<&str>, out: &mut Vec<BrandStyleDiagnostic>) {
        if self.brand_issues.is_empty() {
            return;
        }
        let selected = code.map_or(Some(0), |code| self.brand_of(code).map(|brand| brand.slot));
        for issue in &self.brand_issues {
            let selection = match selected {
                Some(slot) if slot == issue.slot => BrandStyleSelection::Selected,
                None if self
                    .brands
                    .binary_search_by_key(&issue.slot, |brand| brand.slot)
                    .is_err() =>
                {
                    BrandStyleSelection::Indeterminate
                }
                _ => BrandStyleSelection::Unselected,
            };
            out.push(BrandStyleDiagnostic {
                selection,
                ..*issue
            });
        }
    }
}
