// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::Duration;

use egui::text::{LayoutJob, TextFormat};
use egui::{Id, InnerResponse, Response, Sense, Ui, vec2};
use p4kx_extraction::Progress;

use super::extraction::number;
use super::report::{self, Line};
use super::task::Status;
use crate::theme::desktop::{MODAL_WIDE_WIDTH, MODAL_WIDTH, row_height};
use crate::theme::ink;
use crate::theme::tokens::{FS_XS, SPACE_3, Weight, font};
use crate::widgets::button::Kind;
use crate::widgets::frames::{self, Tone};
use crate::widgets::placement;
use crate::widgets::rows::paint_divider;
use crate::widgets::text::paint_left;
use crate::{
    ChangeExtractionText, ExtractionStatus, ExtractionSummary, ExtractionText as T, Model, Text,
    Texts,
};

const REFRESH: Duration = Duration::from_millis(100);
const WINDOW: &str = "extraction-run";

pub(super) fn show(ui: &Ui, model: &mut Model) {
    let Some(extraction) = model.extraction() else {
        return;
    };
    if extraction.is_folder_conversion() {
        super::folder_conversion_outcome::show(ui, model);
        return;
    }
    let texts = model.texts();
    let path = extraction.folder().display().to_string();
    let mut cancel = false;
    let mut open = true;
    match extraction.status() {
        ExtractionStatus::Running(progress) => {
            let cancelling = extraction.is_cancelled();
            let title = texts.get(T::RunningTitle);
            let shown = placement::window(ui.ctx(), &title, Tone::Normal)
                .id(Id::unique(WINDOW))
                .collapsible(false)
                .resizable(false)
                .default_width(MODAL_WIDTH)
                .show(ui.ctx(), |ui| {
                    frames::head(ui, (&title, Tone::Normal), false, None);
                    cancel = running(texts, progress).window(ui, texts, &title, cancelling);
                });
            decorate(ui, shown, Tone::Normal);
            ui.ctx().request_repaint_after(REFRESH);
        }
        ExtractionStatus::Finished(summary) => {
            let title = if summary.archive_changed() {
                T::SummaryChangedTitle
            } else if summary.cancelled().is_empty() {
                T::SummaryTitle
            } else {
                T::SummaryCancelledTitle
            };
            let side = extraction.is_comparison_side();
            outcome_window(ui, texts, (title, Tone::Normal), &mut open, |ui| {
                ui.push_id(extraction.id(), |ui| finished(ui, texts, summary, side));
            });
        }
        ExtractionStatus::Failed(reason) => {
            let text = match reason {
                Some(reason) => texts.format(
                    T::Failed,
                    &[("path", path.into()), ("reason", reason.to_owned().into())],
                ),
                None => texts.format(T::Stopped, &[("path", path.into())]),
            };
            outcome_window(ui, texts, (T::FailedTitle, Tone::Danger), &mut open, |ui| {
                super::warning_notice::failure(ui, "extraction-failed", &text, ink::error());
            });
        }
    }
    if cancel {
        model.cancel_extraction();
    }
    if !open {
        model.close_extraction();
    }
}

pub(super) fn decorate<R>(ui: &Ui, shown: Option<InnerResponse<R>>, tone: Tone) {
    if let Some(shown) = shown {
        frames::modal_decoration(ui.ctx(), shown.response.layer_id, shown.response.rect, tone);
        super::regions::record(ui.ctx(), |regions| {
            regions.dialogs.push(shown.response.rect);
        });
    }
}

pub(super) fn outcome_window(
    ui: &Ui,
    texts: &Texts,
    (title, tone): (impl Into<Text>, Tone),
    open: &mut bool,
    body: impl FnOnce(&mut Ui),
) {
    let mut close = false;
    let title = texts.get(title);
    let close_dialog = texts.get(Text::CloseDialog);
    let shown = placement::window(ui.ctx(), &title, tone)
        .id(Id::unique(WINDOW))
        .collapsible(false)
        .default_width(MODAL_WIDE_WIDTH)
        .show(ui.ctx(), |ui| {
            let closed = frames::head(ui, (&title, tone), false, Some(&close_dialog));
            let room = placement::body_room(ui);
            frames::scrolling_body_in(ui, (WINDOW, room), body);
            close = close_foot(ui, texts) || closed;
        });
    decorate(ui, shown, tone);
    if close {
        *open = false;
    }
}

pub(super) fn close_foot(ui: &mut Ui, texts: &Texts) -> bool {
    frames::foot_rule(ui);
    frames::foot_action(ui, &texts.get(T::Close), Kind::Cta)
}

fn running(texts: &Texts, progress: Progress) -> Status {
    Status::entries(
        texts,
        T::Progress,
        (progress.entries_done, progress.entries_total),
        flieder_egui::progress::Count::new(progress.bytes_done, progress.bytes_total),
        T::RunningTitle,
    )
}

fn result_state(summary: &ExtractionSummary) -> flieder_egui::feedback::ResultState {
    use flieder_egui::feedback::ResultState;
    if summary.archive_changed() || (!summary.failures().is_empty() && summary.extracted() == 0) {
        ResultState::Failed
    } else if !summary.cancelled().is_empty() {
        ResultState::Cancelled
    } else if !summary.failures().is_empty()
        || !summary.unconverted().is_empty()
        || !summary.skipped().is_empty()
    {
        ResultState::Partial
    } else {
        ResultState::Complete
    }
}

fn finished(ui: &mut Ui, texts: &Texts, summary: &ExtractionSummary, comparison_side: bool) {
    if summary.archive_changed() {
        let note = if comparison_side {
            texts.get(ChangeExtractionText::SummaryChanged)
        } else {
            texts.get(T::SummaryChanged)
        };
        ui.colored_label(ink::warning(), note);
    }
    let mut counts = vec![
        ("extracted", number(texts, summary.extracted())),
        ("skipped", number(texts, summary.skipped().len())),
        ("failed", number(texts, summary.failures().len())),
        ("cancelled", number(texts, summary.cancelled().len())),
    ];
    let text = summary.converted().map_or(T::SummaryCounts, |converted| {
        counts.push(("converted", number(texts, converted)));
        T::SummaryCountsConverted
    });
    let title = texts.format(text, &counts);
    let id = ui.make_persistent_id("extraction-summary");
    let _ = flieder_egui::feedback::Summary::new(id, result_state(summary), &title).show(
        ui,
        &[],
        None,
        |ui| {
            details(ui, texts, summary);
        },
    );
}

fn details(ui: &mut Ui, texts: &Texts, summary: &ExtractionSummary) {
    use flieder_egui::feedback::{Property, PropertyEvent};
    if summary.excluded_parts() > 0 {
        let parts = summary.excluded_parts();
        let args = [
            ("count", u64::try_from(parts).unwrap_or(u64::MAX).into()),
            ("number", number(texts, parts)),
        ];
        let note = texts.format(T::SummaryExcludedParts, &args);
        ui.colored_label(ink::muted(), note);
    }
    super::extraction_record_lists::counts(ui, texts, summary);
    let raw = summary.target().to_string_lossy();
    let target = crate::shown_line::full_text(&raw);
    let copy = texts.get(Text::PreviewCopy);
    let heading = texts.get(T::TargetHeading);
    let property = Property::new(
        ui.make_persistent_id("summary-target"),
        &heading,
        Some(&target),
        "",
    )
    .copy(&copy, &raw)
    .show(ui);
    if let Some(PropertyEvent::Copy(value)) = property {
        super::status::copy(ui, value.to_owned());
    }
    lists(ui, texts, summary);
}

pub(super) fn lists(ui: &mut Ui, texts: &Texts, summary: &ExtractionSummary) {
    for (heading, failed) in [
        (T::SummaryFailed, summary.failures()),
        (T::SummaryUnconverted, summary.unconverted()),
    ] {
        report::list(ui, texts, heading, failed, true, |failure| {
            let args = [
                ("path", failure.path.as_str().into()),
                ("reason", failure.reason.as_str().into()),
            ];
            Line::failure(texts.format(T::SummaryFailure, &args), &failure.reason)
        });
    }
    super::extraction_record_lists::show(ui, texts, summary);
    for (heading, lines) in [
        (T::SummaryTextureReceipts, summary.merged_texture_receipts()),
        (T::SummaryFileOriginReceipts, summary.file_origin_receipts()),
        (T::SummarySkipped, summary.skipped()),
        (T::SummaryCancelled, summary.cancelled()),
    ] {
        report::plain(ui, texts, heading, lines, false);
    }
}

pub(super) fn list_row(ui: &mut Ui, text: &str, reason: Option<usize>) {
    let _response = list_row_response(ui, text, reason);
}

pub(super) fn list_row_response(ui: &mut Ui, text: &str, reason: Option<usize>) -> Response {
    let size = vec2(ui.available_width(), row_height());
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    let inner = rect.shrink2(vec2(SPACE_3, 0.0));
    let (path, cause) = reason
        .and_then(|start| text.split_at_checked(start))
        .unwrap_or((text, ""));
    let mut job = LayoutJob::default();
    let font = font(FS_XS, Weight::Regular);
    for (part, colour) in [(path, ink::text()), (cause, ink::error())] {
        job.append(part, 0.0, TextFormat::simple(font.clone(), colour));
    }
    job.wrap.max_width = inner.width();
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    paint_left(ui, inner, galley, ink::text());
    paint_divider(ui.painter(), rect);
    response
}
