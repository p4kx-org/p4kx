// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::Ui;
use flieder_egui::i18n::FluentValue;

use super::{hex_view, reading};
use crate::theme::ink;
use crate::widgets::frames;
use crate::widgets::scroll_region::Jump;
use crate::{
    PREVIEW_SIZE_LIMIT, Preview, PreviewContents, PreviewStatus, PreviewTab, ScrollText, Text,
    Texts, format,
};

/// Shows what the Text and Hex tabs show of the Entry read: the data, or why there are none.
pub(super) fn status_body(
    ui: &mut Ui,
    texts: &Texts,
    preview: &Preview,
    (path, size): (&str, u64),
    (tab, jump): (PreviewTab, Option<Jump<'_>>),
) {
    let jump = jump.filter(|_| preview.xml().is_none());
    let path_arg = || ("path", FluentValue::from(path.to_owned()));
    let language = texts.language();
    frames::preview_body().show(ui, |ui| match preview.status() {
        PreviewStatus::Loading => {
            let message = texts.format(Text::PreviewLoading, &[path_arg()]);
            let _ = flieder_egui::feedback::Surface::new(
                ui.make_persistent_id("loading"),
                flieder_egui::feedback::Phase::Loading,
                &message,
                path,
            )
            .show(ui);
        }
        PreviewStatus::TooLarge => {
            ui.label(texts.format(
                Text::PreviewTooLarge,
                &[
                    path_arg(),
                    ("size", format::size(size, language).into()),
                    ("limit", format::size(PREVIEW_SIZE_LIMIT, language).into()),
                ],
            ));
        }
        PreviewStatus::Failed(reason) => {
            let text = reason.map_or_else(
                || texts.format(Text::PreviewStopped, &[path_arg()]),
                |reason| {
                    texts.format(
                        Text::PreviewFailed,
                        &[path_arg(), ("reason", reason.to_owned().into())],
                    )
                },
            );
            let _ = flieder_egui::feedback::Surface::new(
                ui.make_persistent_id("failed"),
                flieder_egui::feedback::Phase::Failed,
                &text,
                path,
            )
            .show(ui);
        }
        status @ (PreviewStatus::ArchiveChanged
        | PreviewStatus::KeyRequired
        | PreviewStatus::KeyRejected) => note(ui, texts, status, path),
        PreviewStatus::Ready(contents) => ready(ui, texts, contents, (tab, jump)),
    });
}

/// Shows the note that stands for the preview of an Entry that cannot be read until the Archive is
/// reloaded or has the right key.
fn note(ui: &mut Ui, texts: &Texts, status: PreviewStatus<'_>, path: &str) {
    let path = [("path", FluentValue::from(path.to_owned()))];
    let (colour, text) = match status {
        PreviewStatus::KeyRequired => (
            ink::warning(),
            texts.format(Text::PreviewKeyRequired, &path),
        ),
        PreviewStatus::KeyRejected => (ink::error(), texts.format(Text::PreviewKeyRejected, &path)),
        _ => (ink::warning(), texts.get(Text::PreviewArchiveChanged)),
    };
    ui.colored_label(colour, text);
}

fn ready(
    ui: &mut Ui,
    texts: &Texts,
    contents: &PreviewContents,
    (tab, jump): (PreviewTab, Option<Jump<'_>>),
) {
    if contents.is_truncated() {
        let language = texts.language();
        let shown = u64::try_from(contents.bytes().len()).unwrap_or(u64::MAX);
        let note = texts.format(
            Text::PreviewTruncated,
            &[
                ("shown", format::number(shown, language).into()),
                ("total", format::number(contents.size(), language).into()),
            ],
        );
        ui.colored_label(ink::warning(), note);
    }
    match tab {
        PreviewTab::Hex => hex_view::hex_rows(ui, texts, contents),
        _ => text_rows(ui, texts, contents, jump),
    }
}

fn text_rows(ui: &mut Ui, texts: &Texts, contents: &PreviewContents, jump: Option<Jump<'_>>) {
    let id = ui.make_persistent_id("preview-text");
    let count = contents.line_count();
    reading::Page::numbered(
        ui,
        id,
        count,
        count,
        reading::Columns::One(texts.get(ScrollText::Column)),
    )
    .show(
        ui,
        &texts.get(ScrollText::Text),
        Jump::target(jump),
        |index, _| {
            let text = crate::shown_line::full_text(contents.line(index));
            Some(reading::Row::plain((index + 1).to_string(), text))
        },
        |_, _, _| {},
    );
}
