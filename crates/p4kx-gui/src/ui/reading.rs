// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::{Cell, OnceCell};

use egui::{Id, IdSalt, Response, TextStyle, Ui, scroll_area::State, vec2};
use flieder_egui::reading::{Line, Lines, Mark};

use crate::widgets::scroll_region::{self, Stand};

pub(super) struct Row {
    pub(super) gutter: String,
    pub(super) text: String,
    pub(super) name: Option<String>,
    pub(super) mark: Option<(Mark, String)>,
}

impl Row {
    pub(super) fn plain(gutter: impl Into<String>, text: String) -> Self {
        Self {
            gutter: gutter.into(),
            text,
            name: None,
            mark: None,
        }
    }

    fn line(&self) -> Line<'_> {
        let line = Line::new(&self.gutter, &self.text);
        match &self.mark {
            Some((mark, label)) => line.marked(*mark, label),
            None => line,
        }
    }
}

pub(super) struct Page {
    id: Id,
    count: usize,
    columns: Columns,
    gutter: f32,
}

pub(super) enum Columns {
    One(String),
    Pair([String; 2]),
}

impl Page {
    pub(super) fn numbered(
        ui: &Ui,
        id: Id,
        count: usize,
        largest: usize,
        columns: Columns,
    ) -> Self {
        Self::new(ui, id, count, &largest.to_string(), columns)
    }

    pub(super) fn new(ui: &Ui, id: Id, count: usize, sample: &str, columns: Columns) -> Self {
        let gutter = ui
            .painter()
            .layout_no_wrap(
                sample.to_owned(),
                TextStyle::Monospace.resolve(ui.style()),
                ui.visuals().text_color(),
            )
            .size()
            .x
            .ceil();
        Self {
            id,
            count,
            columns,
            gutter,
        }
    }

    pub(super) fn show(
        self,
        ui: &mut Ui,
        name: &str,
        jump: Option<usize>,
        mut source: impl FnMut(usize, usize) -> Option<Row>,
        mut inspect: impl FnMut(&Ui, usize, Response),
    ) {
        let height = ui
            .text_style_height(&TextStyle::Monospace)
            .max(ui.spacing().interact_size.y);
        let stride = height + ui.spacing().item_spacing.y;
        let viewport = ui.available_rect_before_wrap();
        let region = scroll_region::begin(ui, (self.id, || name.to_owned()), stride);
        let state_id = ui.make_persistent_id(IdSalt::new(self.id));
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "Keyboard scroll offsets are clamped to the viewport"
        )]
        let jump = jump.or_else(|| {
            region
                .requested()
                .map(|position| (position.y / stride).round() as usize)
        });
        self.paint(
            ui,
            viewport.height(),
            stride,
            jump,
            &mut source,
            &mut inspect,
        );
        let state = State::load(ui.ctx(), state_id).unwrap_or_default();
        #[expect(
            clippy::cast_precision_loss,
            reason = "Scroll extents use logical points"
        )]
        let content = vec2(
            viewport.width(),
            ((self.count as f32).mul_add(stride, -ui.spacing().item_spacing.y)).max(0.0),
        );
        region.finish(
            ui,
            viewport,
            Stand {
                offset: state.clamped_offset(),
                view: viewport.size(),
                content,
            },
        );
    }

    fn paint(
        &self,
        ui: &mut Ui,
        height: f32,
        stride: f32,
        jump: Option<usize>,
        source: &mut impl FnMut(usize, usize) -> Option<Row>,
        inspect: &mut impl FnMut(&Ui, usize, Response),
    ) {
        let lines = Lines::new(self.id, self.count).gutter(self.gutter);
        let names;
        let (lines, labels): (_, &[&str]) = match &self.columns {
            Columns::One(label) => (lines, &[label.as_str()]),
            Columns::Pair(pair) => {
                names = pair.each_ref().map(String::as_str);
                (lines.paired(), &names)
            }
        };
        let ctx = ui.ctx().clone();
        // Lines borrows decoded text until both lanes have been laid out.
        let first = Cell::new(None);
        let capacity = visible_rows(height, stride).min(self.count);
        let slots: Vec<OnceCell<Option<Row>>> = std::iter::repeat_with(OnceCell::new)
            .take(capacity * labels.len())
            .collect();
        let slot = |index: usize, side: usize| {
            let start = first.get().unwrap_or(index);
            first.set(Some(start));
            slots.get(index.checked_sub(start)? * labels.len() + side)
        };
        let mut responses = Vec::new();
        lines.show_named(
            ui,
            jump,
            labels,
            |index, side| {
                slot(index, side)?
                    .get_or_init(|| source(index, side))
                    .as_ref()
                    .map(Row::line)
            },
            |index, side, response| {
                if let Some(name) = slot(index, side)
                    .and_then(OnceCell::get)
                    .and_then(Option::as_ref)
                    .and_then(|row| row.name.as_deref())
                {
                    ctx.accesskit_node_builder(response.id, |node| {
                        node.set_label(name);
                        node.set_value(name);
                    });
                }
                responses.push((index, response));
            },
        );
        for (index, response) in responses {
            inspect(ui, index, response);
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "The viewport bounds the visible row count"
)]
fn visible_rows(height: f32, stride: f32) -> usize {
    // One partially visible first row and one look-ahead row.
    (height / stride).ceil() as usize + 2
}

#[cfg(test)]
mod tests {
    use egui::accesskit::Role;
    use egui::{Id, Key};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use flieder_egui::reading::Lines;

    use super::{Columns, Page, Row};

    #[test]
    fn horizontal_keys_move_only_the_focused_diff_column() {
        let id = Id::unique("diff");
        let labels = ["Old", "New"];
        let mut host = Harness::builder().with_size([480.0, 180.0]).build_ui(|ui| {
            let columns = Columns::Pair(labels.map(str::to_owned));
            Page::numbered(ui, id, 1, 1, columns).show(
                ui,
                "Diff",
                None,
                |_, _| Some(Row::plain("1", "wide line ".repeat(100))),
                |_, _, _| {},
            );
        });
        let lines = Lines::new(id, 1).paired();
        let columns = labels.into_iter().enumerate();
        for (index, label) in columns {
            host.get_by_role_and_label(Role::ScrollView, label).focus();
            host.run_steps(2);
            host.key_press(Key::ArrowRight);
            host.run_steps(2);
            assert!(lines.column(&host.ctx, index).unwrap().offset > 0.0);
            assert_eq!(lines.column(&host.ctx, 1 - index).unwrap().offset, 0.0);
            host.key_press(Key::Home);
            host.run_steps(2);
            assert_eq!(lines.column(&host.ctx, index).unwrap().offset, 0.0);
        }
    }
}
