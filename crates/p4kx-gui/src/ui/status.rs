// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::Duration;

use egui::{Align, Color32, Label, Layout, Ui};
use flieder_egui::i18n::FluentValue;
use flieder_egui::{design::Message, feedback::Strip};

use p4kx_extraction::Build;

use crate::theme::desktop::{SPINNER_INLINE, STATUS_ITEM_PADDING_X, STATUS_PATH_MAX_WIDTH};
use crate::theme::ink;
use crate::theme::tokens::{FS_XS, Weight};
use crate::widgets::indicator;
use crate::widgets::text::{link, plain};
use crate::{Browser, ContainerText, Model, Place, Text, Texts, format};

const CONFIRMATION: Duration = Duration::from_secs(4);

pub(super) fn copy(ui: &Ui, value: String) {
    ui.ctx().copy_text(value);
    ui.data_mut(|data| data.insert_temp(egui::Id::unique("p4kx-copied"), true));
}

pub(super) fn confirmations(ui: &Ui, model: &mut Model) {
    if ui.data_mut(|data| data.remove_temp::<bool>(egui::Id::unique("p4kx-copied"))) == Some(true) {
        model.confirmations.push(model.texts().get(Text::Copied));
    }
    let close = model.texts().shared(Message::Close);
    let id = ui.make_persistent_id("copy-confirmation");
    let _ = model.confirmations.show_toast(ui, id, close, CONFIRMATION);
}

/// Shows the status bar, the desktop density of `.footer`.
pub(super) fn show(ui: &mut Ui, model: &Model) {
    let texts = model.texts();
    ui.spacing_mut().item_spacing.x = STATUS_ITEM_PADDING_X;
    ui.horizontal_centered(|ui| {
        if let Some(path) = model.opening_path() {
            indicator::spinner(ui, SPINNER_INLINE);
            let path = crate::shown_line::path(path);
            item(
                ui,
                texts.format(Text::StatusOpening, &[("path", path.into())]),
                ink::accent(),
            );
        } else if let Some(failure) = model.failure() {
            let path = crate::shown_line::path(&failure.path);
            let text = match &failure.reason {
                Some(reason) => texts.format(
                    Text::StatusFailed,
                    &[("path", path.into()), ("reason", reason.clone().into())],
                ),
                None => texts.format(Text::StatusOpeningStopped, &[("path", path.into())]),
            };
            item(ui, text, ink::error());
        } else if model.browser().is_none() {
            item(ui, texts.get(Text::StatusEmpty), ink::muted());
        }
        if let Some(browser) = model.browser() {
            browser_items(ui, texts, browser);
        }
        if let Some(release) = model.newer_release() {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let text = texts.format(
                    Text::UpdateAvailable,
                    &[("version", release.version.clone().into())],
                );
                link(ui, &text, release.link());
            });
        }
    });
}

fn item(ui: &mut Ui, text: String, colour: Color32) {
    ui.add(
        Label::new(plain(text, FS_XS, Weight::Regular).color(colour))
            .truncate()
            .selectable(false),
    );
}

fn browser_items(ui: &mut Ui, texts: &Texts, browser: &Browser) {
    let language = texts.language();
    let opened = browser.archive_index();
    let entries_text = if browser.place() == Place::Archive {
        Text::StatusEntries
    } else {
        Text::from(ContainerText::StatusEntries)
    };
    let count = |value: usize| u64::try_from(value).unwrap_or(u64::MAX);
    let number =
        |value: usize| -> FluentValue<'static> { format::number(count(value), language).into() };
    let path = crate::shown_line::path(opened.path());
    if opened.is_dataforge_file() {
        Strip::new(&path, "", "").show(ui);
        return;
    }
    let build = (!super::regions(ui.ctx()).header_build)
        .then(|| build_label(texts, opened.build_of_archive()));
    let parts = [
        texts.format(
            entries_text,
            &[
                ("count", count(browser.index().len()).into()),
                ("number", number(browser.index().len())),
            ],
        ),
        texts.format(Text::StatusShown, &[("number", number(browser.view_len()))]),
    ];
    let selection = selected_label(texts, browser, number);
    if let Some(build) = build {
        let [entries, shown] = parts;
        archive_strip(ui, path, &selection, [build, entries, shown]);
    } else {
        archive_strip(ui, path, &selection, parts);
    }
    if browser.is_searching() {
        indicator::spinner(ui, SPINNER_INLINE);
        item(ui, texts.get(Text::StatusSearching), ink::accent());
    }
}

fn archive_strip<const N: usize>(ui: &mut Ui, path: String, selection: &str, parts: [String; N]) {
    let gap = ui.spacing().item_spacing.x;
    let widths = parts.iter().map(|text| {
        crate::widgets::text::line(ui, plain(text, FS_XS, Weight::Regular), f32::INFINITY)
            .size()
            .x
            + gap
    });
    let info = widths.sum::<f32>();
    let selected = ui
        .painter()
        .layout_no_wrap(
            selection.to_owned(),
            egui::TextStyle::Body.resolve(ui.style()),
            ink::strong(),
        )
        .size()
        .x;
    let needed = selected + gap + ui.spacing().interact_size.x;
    let available = ui.available_width();
    let wide = available >= info + needed;
    let context = if wide {
        path
    } else {
        format!("{path} · {}", parts.join(" · "))
    };
    let width = if wide {
        (available - info).min(STATUS_PATH_MAX_WIDTH + selected + gap)
    } else {
        available
    };
    ui.allocate_ui_with_layout(
        egui::vec2(width, ui.available_height()),
        Layout::top_down(Align::Min),
        |ui| {
            Strip::new(&context, selection, "").show(ui);
        },
    );
    if wide {
        for part in parts {
            item(ui, part, ink::muted());
        }
    }
}

fn selected_label(
    texts: &Texts,
    browser: &Browser,
    number: impl Fn(usize) -> FluentValue<'static>,
) -> String {
    let selected = ("number", number(browser.checked_count()));
    match browser.hidden_checked_count() {
        0 => texts.format(Text::StatusSelected, &[selected]),
        hidden => texts.format(
            Text::StatusSelectedHidden,
            &[selected, ("hidden", number(hidden))],
        ),
    }
}

/// Formats the version and short manifest ID, or the unknown build label.
pub(super) fn build_label(texts: &Texts, build: Option<&Build>) -> String {
    build.map_or_else(
        || texts.get(Text::StatusBuildUnknown),
        |build| {
            texts.format(
                Text::StatusBuild,
                &[(
                    "build",
                    format!("{} [{}]", build.version(), build.short_build_id()).into(),
                )],
            )
        },
    )
}
