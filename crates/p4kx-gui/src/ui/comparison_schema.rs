// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Frame, Margin, Ui, vec2};
use flieder_egui::collections::{Cell, Collection, Column, Direction, Sort};
use p4kx_comparison::{KindCounts, SchemaChangeKind};

use crate::theme::desktop::TOOLBAR_PADDING;
use crate::theme::ink;
use crate::theme::tokens::{FS_XS, Weight};
use crate::widgets::frames::px;
use crate::widgets::text::plain;
use crate::{
    ComparisonText, ComparisonView, Model, SchemaRow, SchemaRowKind, SchemaText, SchemaView, Text,
    Texts, format,
};

const HEADS: [Text; 7] = [
    Text::Comparison(ComparisonText::ColumnChange),
    Text::Schema(SchemaText::ColumnKind),
    Text::Schema(SchemaText::ColumnName),
    Text::Schema(SchemaText::ColumnOld),
    Text::Schema(SchemaText::ColumnNew),
    Text::Schema(SchemaText::ColumnOldRecords),
    Text::Schema(SchemaText::ColumnNewRecords),
];

/// Shows the schema list: the counts per level and the virtual list of the structs, enums and
/// their members that differ, or why the schemas could not be compared.
pub(super) fn show(ui: &mut Ui, model: &Model) {
    let Some(view) = model.comparison().view() else {
        return;
    };
    let Some(schema) = view.schema() else {
        return;
    };
    let texts = model.texts();
    let schema = match schema {
        Ok(schema) => schema,
        Err(reason) => {
            let text = texts.format(SchemaText::Failed, &[("reason", reason.to_owned().into())]);
            note(ui, text, ink::error());
            return;
        }
    };
    counts(ui, texts, schema);
    if schema.rows().is_empty() {
        note(ui, texts.get(SchemaText::NoDifferences), ink::muted());
        return;
    }
    table(ui, texts, view, schema.rows());
}

fn note(ui: &mut Ui, text: String, colour: egui::Color32) {
    Frame::NONE
        .inner_margin(Margin::symmetric(
            px(TOOLBAR_PADDING),
            if ink::branded() {
                0
            } else {
                px(TOOLBAR_PADDING)
            },
        ))
        .show(ui, |ui| {
            ui.label(plain(text, FS_XS, Weight::Regular).color(colour));
        });
}

fn counts(ui: &mut Ui, texts: &Texts, schema: &SchemaView) {
    let language = texts.language();
    let number = |value: u64| format::number(value, language);
    let counts = schema.counts();
    Frame::NONE
        .inner_margin(Margin::symmetric(
            px(TOOLBAR_PADDING),
            if ink::branded() {
                0
            } else {
                px(TOOLBAR_PADDING)
            },
        ))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(TOOLBAR_PADDING, TOOLBAR_PADDING / 2.0);
            ui.horizontal_wrapped(|ui| {
                for (label, kinds) in [
                    (SchemaText::LabelStructs, counts.structs),
                    (SchemaText::LabelProperties, counts.properties),
                    (SchemaText::LabelEnums, counts.enums),
                    (SchemaText::LabelOptions, counts.options),
                ] {
                    let KindCounts {
                        added,
                        removed,
                        changed,
                    } = kinds;
                    let text = texts.format(
                        SchemaText::Counts,
                        &[
                            ("label", texts.get(label).into()),
                            ("added", number(added).into()),
                            ("removed", number(removed).into()),
                            ("changed", number(changed).into()),
                        ],
                    );
                    ui.label(plain(text, FS_XS, Weight::Regular).color(ink::text()));
                }
            });
        });
}

struct Labels {
    heads: [String; 7],
    chips: [String; 3],
    none: String,
}

impl Labels {
    fn of(texts: &Texts) -> Self {
        Self {
            heads: HEADS.map(|text| texts.get(text)),
            chips: [
                ComparisonText::Added,
                ComparisonText::Removed,
                ComparisonText::Changed,
            ]
            .map(|text| texts.get(text)),
            none: texts.get(ComparisonText::NoSize),
        }
    }
}

const fn kind_text(kind: SchemaRowKind) -> SchemaText {
    match kind {
        SchemaRowKind::Struct => SchemaText::KindStruct,
        SchemaRowKind::Parent => SchemaText::KindParent,
        SchemaRowKind::Property => SchemaText::KindProperty,
        SchemaRowKind::Enum => SchemaText::KindEnum,
        SchemaRowKind::Option => SchemaText::KindOption,
    }
}

const fn change(kind: SchemaChangeKind) -> usize {
    match kind {
        SchemaChangeKind::Added => 0,
        SchemaChangeKind::Removed => 1,
        _ => 2,
    }
}

fn value(texts: &Texts, labels: &Labels, row: &SchemaRow, column: usize) -> String {
    match column {
        0 => labels
            .chips
            .get(change(row.change()))
            .cloned()
            .unwrap_or_default(),
        1 => texts.get(kind_text(row.kind())),
        2 => row.name().to_owned(),
        3 | 4 => {
            let value = if column == 3 {
                row.old_text()
            } else {
                row.new_text()
            };
            if value.is_empty() {
                labels.none.clone()
            } else {
                value.to_owned()
            }
        }
        _ => row.records().map_or_else(String::new, |counts| {
            format::number(
                if column == 5 { counts.old } else { counts.new },
                texts.language(),
            )
        }),
    }
}

fn row_name(texts: &Texts, parts: &[&str]) -> String {
    let [change, kind, name, ..] = parts else {
        return parts.join(" ");
    };
    texts.format(
        SchemaText::Row,
        &[
            ("change", (*change).into()),
            ("kind", (*kind).into()),
            ("name", (*name).into()),
        ],
    )
}

fn table(ui: &mut Ui, texts: &Texts, view: &ComparisonView, rows: &[SchemaRow]) {
    let id = ui.make_persistent_id("comparison-schema");
    let labels = Labels::of(texts);
    let directions = labels.heads.each_ref().map(|column| {
        [Text::SortAscending, Text::SortDescending]
            .map(|key| texts.format(key, &[("column", column.as_str().into())]))
    });
    let columns: Vec<_> = labels
        .heads
        .iter()
        .zip(&directions)
        .enumerate()
        .map(|(index, (head, [up, down]))| {
            let column = Column::new(head);
            match index {
                0 | 2 => column.sortable(up, down),
                5 | 6 => column.numeric().sortable(up, down),
                _ => column,
            }
        })
        .collect();
    let mut state = super::indexed::load(ui, id, view.generation(), rows.len());
    let name = |parts: &[&str]| row_name(texts, parts);
    let [added, removed, _] = &labels.chips;
    let result = Collection::table(id, &texts.get(SchemaText::Tab), &columns)
        .striped()
        .cell_navigation()
        .with_row_name(&name)
        .decorate(&|_, column, text| {
            if column == 0 {
                let symbol = if text == added {
                    "+"
                } else if text == removed {
                    "−"
                } else {
                    "∆"
                };
                Cell::new("").symbol(symbol).badge(text)
            } else {
                Cell::new(text)
            }
        })
        .show(ui, &mut state, |index, column| {
            rows.get(index)
                .map_or_else(String::new, |row| value(texts, &labels, row, column))
        });
    if let Some(sort) = result.sort {
        super::indexed::order(&mut state, ordered(rows, sort), sort);
        ui.ctx().request_repaint();
    }
    super::indexed::store(ui, id, view.generation(), state);
}

/// Sorts complete definitions so members stay with their parent.
fn ordered(rows: &[SchemaRow], sort: Sort) -> Vec<usize> {
    let mut groups = Vec::new();
    let mut start = 0;
    for (index, row) in rows.iter().enumerate() {
        if index > 0 && !row.is_member() {
            groups.push(start..index);
            start = index;
        }
    }
    groups.push(start..rows.len());
    groups.sort_by(|left, right| {
        let (Some(a), Some(b)) = (rows.get(left.start), rows.get(right.start)) else {
            return std::cmp::Ordering::Equal;
        };
        let count = |row: &SchemaRow| {
            row.records()
                .map(|n| if sort.column == 5 { n.old } else { n.new })
        };
        let order = match sort.column {
            0 => change(a.change()).cmp(&change(b.change())),
            2 => a.name().cmp(b.name()),
            _ => count(a).cmp(&count(b)),
        };
        if sort.direction == Direction::Ascending {
            order
        } else {
            order.reverse()
        }
    });
    groups.into_iter().flatten().collect()
}
