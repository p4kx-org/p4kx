// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Id, IdSalt, Label, TextStyle, Ui, scroll_area::State, vec2};
use flieder_egui::reading::{LayoutKey, Report};
use std::borrow::Cow;

use super::extraction::number;
use super::record_line::record_line;
use crate::theme::desktop::SECTION_LIST_HEIGHT;
use crate::theme::ink;
use crate::theme::tokens::SPACE_2;
use crate::widgets::rows::section_header;
use crate::widgets::scroll_region::{self, Stand};
use crate::{FailedRecord, RenameText, RenamedRecord, ScrollText, Text, Texts};

pub(super) struct Line<'a> {
    text: Cow<'a, str>,
    reason: Option<usize>,
}
impl Line<'_> {
    pub(super) fn failure(text: String, reason: &str) -> Self {
        let at = text.strip_suffix(reason).map(str::len);
        Self {
            text: text.into(),
            reason: at,
        }
    }
}

pub(super) fn records(
    ui: &mut Ui,
    texts: &Texts,
    (title, message): (impl Into<Text>, impl Into<Text> + Copy),
    failures: &[FailedRecord],
    renamed: &[RenamedRecord],
) {
    list(ui, texts, title, failures, true, |item| {
        let text = record_line(texts, message, &item.record_path, &item.guid, &item.reason);
        Line::failure(text, &item.reason)
    });
    list(ui, texts, RenameText::Heading, renamed, true, |item| {
        let reason = crate::texts::describe_rename(texts, item.cause);
        let text = record_line(
            texts,
            RenameText::Line,
            &item.record_path,
            &item.guid,
            &reason,
        );
        Line {
            text: text.into(),
            reason: None,
        }
    });
}

pub(super) fn formatted(
    ui: &mut Ui,
    texts: &Texts,
    (label, salt): (&str, &str),
    lines: &[String],
    open: bool,
) {
    if lines.is_empty() {
        return;
    }
    let id = ui.make_persistent_id(salt);
    ui.add_space(SPACE_2);
    if section_header(ui, id, label, open) {
        show(ui, texts, id.with("rows"), label, lines, |text| Line {
            text: Cow::Borrowed(text),
            reason: None,
        });
    }
}

pub(super) fn plain(
    ui: &mut Ui,
    texts: &Texts,
    title: impl Into<Text>,
    lines: &[String],
    open: bool,
) {
    list(ui, texts, title, lines, open, |text| Line {
        text: Cow::Borrowed(text),
        reason: None,
    });
}

/// The parent scope identifies the immutable result of one run.
pub(super) fn list<'a, T>(
    ui: &mut Ui,
    texts: &Texts,
    title: impl Into<Text>,
    items: &'a [T],
    open: bool,
    format: impl Fn(&'a T) -> Line<'a>,
) {
    if items.is_empty() {
        return;
    }
    let heading = title.into();
    let id = ui.make_persistent_id(heading.id());
    let label = texts.format(heading, &[("number", number(texts, items.len()))]);
    ui.add_space(SPACE_2);
    if section_header(ui, id, &label, open) {
        show(ui, texts, id.with("rows"), &label, items, format);
    }
}

#[derive(Clone)]
struct Index {
    layout: LayoutKey,
    offsets: Vec<f32>,
    keep_end: bool,
}

impl Index {
    fn load(ui: &Ui, id: Id, count: usize, layout: LayoutKey, step: f32) -> Self {
        if let Some(index) = ui.data_mut(|d| d.remove_temp::<Option<Self>>(id).flatten())
            && index.layout == layout
            && index.offsets.len() == count + 1
        {
            return index;
        }
        let mut offsets = Vec::with_capacity(count + 1);
        offsets.push(0.0);
        for _ in 0..count {
            offsets.push(offsets.last().copied().unwrap_or_default() + step);
        }
        Self {
            layout,
            offsets,
            keep_end: false,
        }
    }

    fn height(&self) -> f32 {
        self.offsets.last().copied().unwrap_or_default()
    }

    fn offset(&self, row: usize) -> f32 {
        self.offsets
            .get(row)
            .copied()
            .unwrap_or_else(|| self.height())
    }

    fn step(&self, ui: &Ui, offset: f32, line: f32, height: f32) -> f32 {
        let down = ui.input(|i| i.key_pressed(egui::Key::ArrowDown));
        let up = ui.input(|i| i.key_pressed(egui::Key::ArrowUp));
        let distance = if down {
            let next = self.offsets.partition_point(|&y| y <= offset + 0.5);
            self.offset(next) - offset
        } else if up {
            let prev = self
                .offsets
                .partition_point(|&y| y < offset - 0.5)
                .saturating_sub(1);
            offset - self.offset(prev)
        } else {
            return line;
        };
        if distance >= height || distance <= 0.0 {
            line
        } else {
            distance
        }
    }

    fn update(&mut self, changes: &[(usize, f32)]) {
        let Some(&(start, _)) = changes.first() else {
            return;
        };
        let mut changes = changes.iter().peekable();
        let mut delta = 0.0;
        for (row, offset) in self.offsets.iter_mut().enumerate().skip(start + 1) {
            if let Some(&(_, difference)) = changes.next_if(|(at, _)| *at + 1 == row) {
                delta += difference;
            }
            *offset += delta;
        }
    }
}

/// Measures visible diagnostics and keeps only row starts for the current snapshot.
fn show<'a, T>(
    ui: &mut Ui,
    texts: &Texts,
    id: Id,
    title: &str,
    lines: &'a [T],
    format: impl Fn(&'a T) -> Line<'a>,
) {
    let width = ui.available_width();
    let gap = ui.spacing().item_spacing.y;
    let step = ui.text_style_height(&TextStyle::Body) + gap;
    let profile = Id::unique(ink::layout_key(ui)).value();
    let layout = LayoutKey::new(
        ui,
        (width - ui.spacing().scroll.allocated_width()).max(1.0),
        texts.language().tag(),
        profile,
    );
    let mut index = Index::load(ui, id, lines.len(), layout, step);
    let size = vec2(width, index.height().min(SECTION_LIST_HEIGHT));
    ui.allocate_ui(size, |ui| {
        let view = ui.available_rect_before_wrap();
        let scroll_id = ui.make_persistent_id(IdSalt::new(id));
        let before = State::load(ui.ctx(), scroll_id)
            .unwrap_or_default()
            .clamped_offset()
            .y;
        let region = scroll_region::begin(
            ui,
            (id, || {
                texts.format(ScrollText::List, &[("heading", title.into())])
            }),
            index.step(ui, before, step, view.height()),
        );
        let bottom = (index.height() - view.height()).max(0.0);
        let target = region
            .requested()
            .map(|pos| pos.y)
            .or_else(|| index.keep_end.then_some(bottom));
        let end = target.is_some_and(|y| y > 0.0 && y >= bottom);
        let changes = visible(ui, &index, id, target, lines, &format);
        index.keep_end = end && (!changes.is_empty() || before + 0.5 < bottom);
        if !changes.is_empty() || index.keep_end {
            index.update(&changes);
            ui.ctx()
                .request_discard("visible diagnostic heights changed");
        }
        let offset = State::load(ui.ctx(), scroll_id)
            .unwrap_or_default()
            .clamped_offset();
        region.finish(
            ui,
            view,
            Stand {
                offset,
                view: view.size(),
                content: vec2(width, index.height()),
            },
        );
    });
    ui.data_mut(|d| d.insert_temp(id, Some(index)));
}

fn visible<'a, T>(
    ui: &mut Ui,
    index: &Index,
    id: Id,
    target: Option<f32>,
    lines: &'a [T],
    format: &impl Fn(&'a T) -> Line<'a>,
) -> Vec<(usize, f32)> {
    let gap = ui.spacing().item_spacing.y;
    let jump = target.map(|y| {
        index
            .offsets
            .partition_point(|&offset| offset <= y)
            .saturating_sub(1)
    });
    let mut delta = target.zip(jump).map(|(y, row)| index.offset(row) - y);
    let report = Report::new(id, lines.len(), |row| index.offset(row));
    let mut changes = Vec::new();
    report.show(ui, jump, |ui, row| {
        if let Some(distance) = delta.take()
            && distance.abs() > 0.5
        {
            ui.scroll_with_delta_animation(
                vec2(0.0, distance),
                egui::style::ScrollAnimation::none(),
            );
        }
        let Some(line) = lines.get(row) else { return };
        let formatted = format(line);
        let text = formatted.text.as_ref();
        let height = index.layout.measure(ui, text).y.ceil() + gap;
        let difference = height - (index.offset(row + 1) - index.offset(row));
        if difference.abs() >= 0.5 {
            changes.push((row, difference));
        }
        paint(ui, text, formatted.reason);
    });
    changes
}

fn paint(ui: &mut Ui, text: &str, reason: Option<usize>) {
    let (path, problem) = reason
        .and_then(|at| text.split_at_checked(at))
        .unwrap_or((text, ""));
    let mut job = egui::text::LayoutJob::default();
    let font = TextStyle::Body.resolve(ui.style());
    for (part, colour) in [(path, ink::text()), (problem, ink::error())] {
        job.append(part, 0.0, egui::TextFormat::simple(font.clone(), colour));
    }
    ui.add(Label::new(job).wrap().selectable(true));
}

#[cfg(test)]
mod tests {
    use super::{Line, show};
    use crate::{Language, Texts};
    use egui::{Id, Key, accesskit::Role, vec2};
    use egui_kittest::{Harness, kittest::Queryable};
    use std::{borrow::Cow, cell::Cell};

    #[test]
    fn large_reports_measure_visible_rows_and_keep_the_end_reachable() {
        let texts = Texts::new(Language::BritishEnglish);
        let entries: Vec<_> = (0..10_000).collect();
        let calls = Cell::new(0);
        let mut host = Harness::builder()
            .with_size([600.0, 400.0])
            .with_max_steps(12)
            .with_context_setup(crate::theme::apply)
            .build_ui(|ui| {
                show(
                    ui,
                    &texts,
                    Id::unique("diagnostics"),
                    "Files",
                    &entries,
                    |index| {
                        calls.set(calls.get() + 1);
                        let text = if *index == 0 {
                            "message ".repeat(20)
                        } else if *index >= 9980 && *index < 9999 {
                            "long reason ".repeat(14)
                        } else {
                            format!("entry {index}")
                        };
                        Line {
                            text: Cow::Owned(text),
                            reason: None,
                        }
                    },
                );
            });
        host.run();
        for width in [600.0, 280.0] {
            host.set_size(vec2(width, 400.0));
            host.run();
            host.get_by_role_and_label(Role::ScrollView, "Files, rows")
                .focus();
            host.run();
            host.key_press(Key::End);
            host.run();
            host.get_by_label("entry 9999");
            host.key_press(Key::Home);
            host.run();
            host.get_by_label_contains("message message");
            assert!(host.query_by_label("entry 9999").is_none());
        }
        assert!(
            calls.get() < entries.len(),
            "{} rows formatted",
            calls.get()
        );
    }
}
