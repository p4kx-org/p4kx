// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::Cell;

use egui::{
    EventFilter, Id, Key, Modifiers, Rect, Response, Role, ScrollArea, Sense, Ui, Vec2, WidgetInfo,
    scroll_area::ScrollAreaOutput, vec2,
};

use flieder_egui::ViewTheme;

/// Where a scroll region stood in the last frame.
#[derive(Clone, Copy, Default)]
pub(crate) struct Stand {
    pub(crate) offset: Vec2,
    pub(crate) view: Vec2,
    pub(crate) content: Vec2,
}

impl Stand {
    /// Combines horizontal columns with the separately scrolling rows of a table.
    pub(crate) fn table(outer: &ScrollAreaOutput<ScrollAreaOutput<()>>) -> Self {
        let rows = &outer.inner;
        Self {
            offset: vec2(
                outer.state.clamped_offset().x,
                rows.state.clamped_offset().y,
            ),
            view: vec2(outer.inner_rect.width(), rows.inner_rect.height()),
            content: vec2(outer.content_size.x, rows.content_size.y),
        }
    }
}

/// A row a region scrolls to once: `serial` tells one request from the next, and `applied` holds
/// the serial of the one a region scrolled to last.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Jump<'a> {
    pub(crate) serial: u64,
    pub(crate) row: u64,
    pub(crate) applied: &'a Cell<u64>,
}

impl Jump<'_> {
    /// Returns the first visible row once for each navigation request.
    pub(crate) fn target(jump: Option<Self>) -> Option<usize> {
        let jump = jump?;
        if jump.applied.replace(jump.serial) == jump.serial {
            return None;
        }
        usize::try_from(jump.row.saturating_sub(1)).ok()
    }
}

/// A scroll region between [`begin`] and [`Region::finish`], for content that sets up its own
/// scroll areas.
pub(crate) struct Region {
    focus: Response,
    stand_id: Id,
    requested: Option<Vec2>,
}

impl Region {
    /// Returns where the keys pressed in this frame scroll the region to, or `None` when none was.
    pub(crate) const fn requested(&self) -> Option<Vec2> {
        self.requested
    }

    /// Ends the region after its content was shown in `inner_rect` with the scroll state `stand`.
    pub(crate) fn finish(self, ui: &Ui, inner_rect: Rect, stand: Stand) {
        let mut focus = self.focus;
        focus.rect = inner_rect;
        ViewTheme::focus_inside(ui, &focus);
        ui.data_mut(|data| *data.get_temp_mut_or_default::<Stand>(self.stand_id) = stand);
    }
}

/// Makes the rest of `ui` a focusable region named `label`, like [`show`] does for a scroll area.
pub(crate) fn begin(ui: &Ui, (id, label): (Id, impl Fn() -> String), step: f32) -> Region {
    let stand_id = id.with("scroll-stand");
    let stand: Stand = ui
        .data(|data| data.get_temp::<Stand>(stand_id))
        .unwrap_or_default();
    let focus_id = id.with("scroll-focus");
    let region = ui.available_rect_before_wrap();
    let focus = ui.interact(region, focus_id, Sense::focusable_noninteractive());
    focus.widget_info(|| WidgetInfo::labeled(Role::ScrollView, true, label()));
    if focus.gained_focus() && !ui.clip_rect().contains_rect(focus.rect) {
        ui.scroll_to_rect(ViewTheme::focus_rect(&focus), None);
    }
    let requested = if focus.has_focus() {
        let filter = EventFilter {
            horizontal_arrows: stand.content.x > stand.view.x,
            vertical_arrows: true,
            ..EventFilter::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(focus_id, filter));
        keyboard_offset(ui, stand, step)
    } else {
        None
    };
    Region {
        focus,
        stand_id,
        requested,
    }
}

/// Uses the same row stride for virtualisation and painting.
pub(crate) fn rows<R>(
    area: ScrollArea,
    ui: &mut Ui,
    height: f32,
    count: usize,
    draw: impl FnOnce(&mut Ui, std::ops::Range<usize>) -> R,
) -> ScrollAreaOutput<R> {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        area.show_rows(ui, height, count, draw)
    })
    .inner
}

/// Shows the scroll area that `show` makes of the one it is given as a focusable region: it takes
/// the keyboard focus with Tab, shows the inner focus ring, and scrolls with the arrow keys by
/// `step`, Page Up and Page Down by a page, Home and End to the ends.
///
/// `id` names the region and must differ between regions; `label` is its accessible name.
pub(crate) fn show<R>(
    ui: &mut Ui,
    (id, label): (Id, impl Fn() -> String),
    step: f32,
    area: ScrollArea,
    show: impl FnOnce(ScrollArea, &mut Ui) -> ScrollAreaOutput<R>,
) -> ScrollAreaOutput<R> {
    let region = begin(ui, (id, label), step);
    let mut area = area;
    if let Some(offset) = region.requested() {
        area = area.scroll_offset(offset);
    }
    let output = show(area, ui);
    let stand = Stand {
        offset: output.state.clamped_offset(),
        view: output.inner_rect.size(),
        content: output.content_size,
    };
    region.finish(ui, output.inner_rect, stand);
    output
}

/// Returns where the keys pressed on the focused region scroll to, or `None` when none was.
fn keyboard_offset(ui: &Ui, stand: Stand, step: f32) -> Option<Vec2> {
    // Whole steps keep opposite page jumps symmetric on a row grid.
    let page = ((stand.view.y - step) / step).round().max(1.0) * step;
    let max = (stand.content - stand.view).max(Vec2::ZERO);
    let keys = [
        Key::ArrowDown,
        Key::ArrowUp,
        Key::ArrowRight,
        Key::ArrowLeft,
        Key::PageDown,
        Key::PageUp,
        Key::Home,
        Key::End,
    ];
    let mut offset = None;
    ui.input_mut(|input| {
        if !input.modifiers.is_none() {
            return;
        }
        for key in keys {
            if max.x <= 0.0 && matches!(key, Key::ArrowLeft | Key::ArrowRight) {
                continue;
            }
            if input.consume_key(Modifiers::NONE, key) {
                let at = offset.unwrap_or(stand.offset);
                offset = Some(match key {
                    Key::ArrowDown => at + vec2(0.0, step),
                    Key::ArrowUp => at - vec2(0.0, step),
                    Key::ArrowRight => at + vec2(step, 0.0),
                    Key::ArrowLeft => at - vec2(step, 0.0),
                    Key::PageDown => at + vec2(0.0, page),
                    Key::PageUp => at - vec2(0.0, page),
                    Key::Home => vec2(at.x, 0.0),
                    _ => vec2(at.x, max.y),
                });
            }
        }
    });
    offset.map(|offset| offset.clamp(Vec2::ZERO, max))
}

#[cfg(test)]
mod tests {
    use super::{Cell, Jump};

    #[test]
    fn navigation_includes_one_context_line_and_only_jumps_once() {
        let applied = Cell::new(0);
        for (serial, row, first) in [(1, 10, 9), (2, 1, 0), (3, 0, 0)] {
            let jump = Some(Jump {
                serial,
                row,
                applied: &applied,
            });
            assert_eq!(Jump::target(jump), Some(first));
            assert_eq!(Jump::target(jump), None);
        }
    }
}
