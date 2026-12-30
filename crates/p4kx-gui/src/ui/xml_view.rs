// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

#[path = "record_xml_origins.rs"]
mod record_origins;

use egui::Ui;

use super::reading;
use crate::shown_line::display;
use crate::widgets::scroll_region::Jump;
use crate::{RecordXmlFieldProvenance, ScrollText, Texts, XmlDocument, XmlText};

pub(super) fn show(ui: &mut Ui, texts: &Texts, document: &XmlDocument, jump: Option<Jump<'_>>) {
    show_lines(
        ui,
        texts,
        document,
        jump,
        record_origins::Evidence::Unrequested,
    );
}

pub(super) fn show_record(
    ui: &mut Ui,
    texts: &Texts,
    document: &XmlDocument,
    origins: Option<&[RecordXmlFieldProvenance]>,
) {
    let evidence = origins.map_or(
        record_origins::Evidence::Unknown,
        record_origins::Evidence::Fields,
    );
    show_lines(ui, texts, document, None, evidence);
}

fn show_lines(
    ui: &mut Ui,
    texts: &Texts,
    document: &XmlDocument,
    jump: Option<Jump<'_>>,
    evidence: record_origins::Evidence<'_>,
) {
    let id = ui.make_persistent_id(("xml-view", document.serial()));
    let count = document.line_count();
    reading::Page::numbered(
        ui,
        id,
        count,
        count,
        reading::Columns::One(texts.get(ScrollText::Column)),
    )
    .show(
        ui,
        &texts.get(XmlText::View),
        Jump::target(jump),
        |index, _| {
            Some(reading::Row::plain(
                (index + 1).to_string(),
                display(document.line(index)).text,
            ))
        },
        |ui, index, response| evidence.show(ui, response, texts, document, index),
    );
}
