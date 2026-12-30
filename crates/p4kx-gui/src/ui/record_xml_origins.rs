// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Response, Ui};
use flieder_egui::design::Message;
use flieder_egui::feedback::{Property, PropertyEvent};
use flieder_egui::navigation::{Bar, Event, Item};

use crate::shown_line::full_text;
use crate::ui::source_origin;
use crate::widgets::tooltip;
use crate::{RecordXmlFieldProvenance, Text, Texts, XmlDocument};

const HOVER_FIELDS: usize = 6;

#[derive(Clone, Copy)]
pub(super) enum Evidence<'a> {
    Unrequested,
    Unknown,
    Fields(&'a [RecordXmlFieldProvenance]),
}

impl Evidence<'_> {
    pub(super) fn show(
        self,
        ui: &Ui,
        response: Response,
        texts: &Texts,
        document: &XmlDocument,
        line: usize,
    ) {
        match self {
            Self::Unrequested => (),
            Self::Unknown => {
                tooltip::hover(response, |ui| {
                    tooltip::line(ui, texts.get(source_origin::label(None)));
                });
            }
            Self::Fields(fields) => {
                let Some(fields) = line_fields(fields, document, line) else {
                    return;
                };
                let id = ui.make_persistent_id(("xml-sources", document.serial(), line));
                let title = texts.get(Text::FieldSources);
                let items = [Item::command(line, title.as_str())];
                let choice = Bar::new(id, &title, &items)
                    .without_pointer_preselection()
                    .context_menu(ui, &response);
                let open = matches!(choice, Some(Event::Activate(_)))
                    || ui
                        .data(|data| data.get_temp::<bool>(id))
                        .unwrap_or_default();
                let keep = flieder_egui::dialog::preview(
                    ui,
                    &response,
                    open,
                    &title,
                    texts.shared(Message::Close),
                    |ui| {
                        for (index, field) in fields.iter().enumerate() {
                            let text = fragment(document, field);
                            let label = texts.get(source_origin::label(Some(&field.origin)));
                            if let Some(PropertyEvent::Copy(value)) =
                                Property::new(id.with(index), &label, Some(&text), "\"\"")
                                    .copy(&texts.get(Text::PreviewCopy), &text)
                                    .show(ui)
                            {
                                crate::ui::status::copy(ui, value.to_owned());
                            }
                        }
                    },
                );
                if open || keep {
                    ui.data_mut(|data| data.insert_temp(id, keep));
                }
                if !open && response.hovered() {
                    tooltip::hover(response, |ui| {
                        for field in fields.iter().take(HOVER_FIELDS) {
                            tooltip::line(ui, texts.get(source_origin::label(Some(&field.origin))));
                            tooltip::line(ui, fragment(document, field));
                        }
                        if fields.len() > HOVER_FIELDS {
                            ui.label("…");
                        }
                    });
                }
            }
        }
    }
}

fn line_fields<'a>(
    fields: &'a [RecordXmlFieldProvenance],
    document: &XmlDocument,
    line: usize,
) -> Option<&'a [RecordXmlFieldProvenance]> {
    let line = document.line_range(line)?;
    let start = line.start as u64;
    let end = line.end as u64;
    let first =
        fields.partition_point(|field| field.bytes.start < start && field.bytes.end <= start);
    let last = fields.partition_point(|field| field.bytes.start < end);
    fields.get(first..last).filter(|slice| !slice.is_empty())
}

fn fragment(document: &XmlDocument, field: &RecordXmlFieldProvenance) -> String {
    let fragment = usize::try_from(field.bytes.start)
        .ok()
        .zip(usize::try_from(field.bytes.end).ok())
        .and_then(|(start, end)| document.bytes().get(start..end));
    match fragment {
        Some([]) => String::from("\"\""),
        Some(bytes) => full_text(&String::from_utf8_lossy(bytes)),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use p4kx_extraction::SourceUses;

    use super::{RecordXmlFieldProvenance, XmlDocument, line_fields};

    #[test]
    fn a_line_exposes_every_span_including_empty_values_at_its_start() {
        let origin = SourceUses::new().origin(&[], false);
        let document = XmlDocument::new(b"first\nsecond\n".to_vec(), false);
        let fields: Vec<_> = [0..5, 6..6, 6..8, 8..12]
            .into_iter()
            .map(|bytes| RecordXmlFieldProvenance {
                bytes,
                origin: origin.clone(),
            })
            .collect();
        assert_eq!(
            line_fields(&fields, &document, 0).map(<[_]>::len),
            Some(1),
            "first line"
        );
        assert_eq!(
            line_fields(&fields, &document, 1).map(<[_]>::len),
            Some(3),
            "empty value belongs with the next line"
        );
        assert!(
            line_fields(&fields, &document, 2).is_none(),
            "no line beyond retained XML"
        );
    }
}
