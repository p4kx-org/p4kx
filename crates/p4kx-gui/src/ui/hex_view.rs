// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::Ui;

use super::reading::{Columns, Page, Row};
use crate::{PreviewContents, ScrollText, Texts};

pub(super) fn hex_rows(ui: &mut Ui, texts: &Texts, contents: &PreviewContents) {
    let id = ui.make_persistent_id("preview-hex");
    Page::new(
        ui,
        id,
        contents.hex_row_count(),
        "00000000",
        Columns::One(texts.get(ScrollText::Column)),
    )
    .show(
        ui,
        &texts.get(ScrollText::Hex),
        None,
        |index, _| {
            let name = contents.hex_row(index);
            let (offset, text) = name.split_once("  ")?;
            let mut row = Row::plain(offset, text.to_owned());
            row.name = Some(name);
            Some(row)
        },
        |_, _, _| {},
    );
}
