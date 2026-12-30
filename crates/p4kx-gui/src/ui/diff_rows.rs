// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::Ui;
use flieder_egui::i18n::FluentValue;
use flieder_egui::reading::Mark;
use p4kx_comparison::LineKind;

use super::reading::{Columns, Page, Row};
use crate::shown_line::display;
use crate::{
    ComparisonSide, ComparisonText, DiffCell, DiffDocument, DiffHunk, DiffRow, DiffText,
    ScrollText, Texts,
};

const SIDES: [ComparisonSide; 2] = [ComparisonSide::Old, ComparisonSide::New];

pub(super) struct Rows<'a> {
    pub(super) texts: &'a Texts,
    pub(super) document: &'a DiffDocument,
    pub(super) generation: u64,
    pub(super) current: Option<usize>,
    pub(super) scroll_to: Option<u32>,
}

pub(super) fn show(ui: &mut Ui, rows: &Rows<'_>) {
    let id = ui.make_persistent_id(("comparison-diff-rows", rows.generation));
    let total = rows.document.rows().len();
    let names =
        [ComparisonText::OldArchive, ComparisonText::NewArchive].map(|key| rows.texts.get(key));
    let page = Page::numbered(
        ui,
        id,
        total,
        rows.document.line_count() as usize,
        Columns::Pair(names),
    );
    page.show(
        ui,
        &rows.texts.get(ScrollText::Diff),
        rows.scroll_to.map(|index| index as usize),
        |index, lane| row(rows, index, lane),
        |_, _, _| {},
    );
}

fn row(rows: &Rows<'_>, index: usize, lane: usize) -> Option<Row> {
    let side = *SIDES.get(lane)?;
    match *rows.document.rows().get(index)? {
        DiffRow::Hunk(hunk) => {
            let mut row = Row::plain("", hunk_text(rows, hunk, side));
            if lane == 0 {
                row.name = Some(format!(
                    "{} | {}",
                    row.text,
                    hunk_text(rows, hunk, ComparisonSide::New)
                ));
            }
            if rows.current == Some(hunk as usize) {
                row.mark = Some((Mark::Match, row.text.clone()));
            }
            Some(row)
        }
        DiffRow::Lines { old, new } => {
            let cell = if lane == 0 { old } else { new }?;
            let text = display(rows.document.line(side, cell.line)).text;
            let name = line_name(rows, cell, &text);
            let mut row = Row::plain(cell.line.saturating_add(1).to_string(), text);
            row.name = Some(name);
            row.mark = match cell.kind {
                LineKind::Added => Some((Mark::Added, rows.texts.get(DiffText::MarkerAdded))),
                LineKind::Removed => Some((Mark::Removed, rows.texts.get(DiffText::MarkerRemoved))),
                LineKind::Context => None,
            };
            Some(row)
        }
    }
}

fn line_name(rows: &Rows<'_>, cell: DiffCell, value: &str) -> String {
    let text = match cell.kind {
        LineKind::Context => DiffText::LineContext,
        LineKind::Removed => DiffText::LineRemoved,
        LineKind::Added => DiffText::LineAdded,
    };
    rows.texts.format(
        text,
        &[
            (
                "line",
                FluentValue::from(cell.line.saturating_add(1).to_string()),
            ),
            ("text", value.into()),
        ],
    )
}

fn hunk_text(rows: &Rows<'_>, hunk: u32, side: ComparisonSide) -> String {
    let Some(DiffHunk { old, new, .. }) = rows.document.hunks().get(hunk as usize) else {
        return String::new();
    };
    let lines = if side == ComparisonSide::Old {
        old
    } else {
        new
    };
    if lines.is_empty() {
        return rows.texts.get(DiffText::HunkEmpty);
    }
    rows.texts.format(
        DiffText::Hunk,
        &[
            ("first", lines.start.saturating_add(1).to_string().into()),
            ("last", lines.end.to_string().into()),
        ],
    )
}
