// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::scroll_area::{DragScroll, ScrollBarVisibility, ScrollSource};
use egui::{ScrollArea, Sense, Ui, UiBuilder, Vec2, vec2};

use super::regions;
use crate::theme::window_metrics::{WORK_MIN_HEIGHT, WORK_MIN_WIDTH};

/// Shows `body` in the room below the tab bar. The room never gets smaller than
/// [`WORK_MIN_WIDTH`] by [`WORK_MIN_HEIGHT`] for it: a smaller window scrolls the work surface
/// instead of squeezing the controls of the tab into each other. What `body` lays out beyond
/// its room is clipped, as it is without the scrolling.
pub(super) fn show<R>(
    ui: &mut Ui,
    tab: crate::WorkTab,
    tab_minimum: f32,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    let min_height = WORK_MIN_HEIGHT + super::browse_panels::extra_height(ui.ctx());
    let (size, scroll) = room(
        ui.available_size(),
        flieder_egui::responsive::scroll_space(ui),
        min_height.max(tab_minimum),
    );
    let shown = ScrollArea::new(scroll)
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible)
        .id_salt(("work-surface", tab))
        .auto_shrink(false)
        .scroll_source(ScrollSource {
            drag: DragScroll::Never,
            ..ScrollSource::default()
        })
        .show(ui, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
            child.set_clip_rect(rect.intersect(ui.clip_rect()));
            let id = child.unique_id();
            ui.ctx().accesskit_node_builder(id, |node| {
                node.set_role(egui::accesskit::Role::GenericContainer);
            });
            regions::record(ui.ctx(), |regions| {
                regions.work_ui = Some(id);
                regions.work_room = Some(rect);
            });
            body(&mut child)
        });
    regions::record(ui.ctx(), |regions| regions.work = Some(shown.inner_rect));
    shown.inner
}

/// Reserves each scrollbar only when the minimum workspace requires it.
fn room(available: Vec2, reserved: Vec2, min_height: f32) -> (Vec2, [bool; 2]) {
    let horizontal =
        available.x < WORK_MIN_WIDTH || (available.y < min_height && reserved.x < WORK_MIN_WIDTH);
    let vertical = available.y < min_height || (horizontal && reserved.y < min_height);
    (
        vec2(
            (if vertical { reserved.x } else { available.x }).max(WORK_MIN_WIDTH),
            (if horizontal { reserved.y } else { available.y }).max(min_height),
        ),
        [horizontal, vertical],
    )
}

#[cfg(test)]
mod tests {
    use egui::vec2;

    use super::room;
    use crate::theme::window_metrics::{WORK_MIN_HEIGHT, WORK_MIN_WIDTH, WRAPPED_ACTIONS_HEIGHT};

    const BAR: f32 = 10.0;

    #[test]
    fn a_roomy_surface_stops_scrolling_on_both_axes() {
        let available = vec2(WORK_MIN_WIDTH, WORK_MIN_HEIGHT);
        let reserved = available - vec2(BAR, BAR);
        assert_eq!(
            room(available, reserved, WORK_MIN_HEIGHT),
            (available, [false, false])
        );
        assert_eq!(
            room(available, reserved, WORK_MIN_HEIGHT + BAR).1,
            [true, true]
        );
    }

    #[test]
    fn a_roomy_window_gives_the_tab_all_its_room() {
        let available = vec2(WORK_MIN_WIDTH + 200.0, WORK_MIN_HEIGHT + 100.0);

        assert_eq!(
            room(available, available - vec2(BAR, BAR), WORK_MIN_HEIGHT).0,
            available,
            "all of it"
        );
    }

    #[test]
    fn a_raised_minimum_height_scrolls_a_window_that_met_the_old_one() {
        let available = vec2(WORK_MIN_WIDTH + 200.0, WORK_MIN_HEIGHT + 10.0);

        assert_eq!(
            room(
                available,
                available - vec2(BAR, BAR),
                WORK_MIN_HEIGHT + WRAPPED_ACTIONS_HEIGHT
            )
            .0,
            vec2(
                WORK_MIN_WIDTH + 200.0 - BAR,
                WORK_MIN_HEIGHT + WRAPPED_ACTIONS_HEIGHT
            ),
            "the raised height, narrower by the bar"
        );
    }

    #[test]
    fn a_low_window_keeps_the_height_and_makes_room_for_the_vertical_bar() {
        let wide = vec2(WORK_MIN_WIDTH + 200.0, WORK_MIN_HEIGHT - 100.0);

        assert_eq!(
            room(wide, wide - vec2(BAR, BAR), WORK_MIN_HEIGHT).0,
            vec2(WORK_MIN_WIDTH + 200.0 - BAR, WORK_MIN_HEIGHT),
            "the minimum height, narrower by the bar"
        );
    }

    #[test]
    fn a_small_window_keeps_both_minimums() {
        let small = vec2(WORK_MIN_WIDTH - 100.0, WORK_MIN_HEIGHT - 100.0);

        assert_eq!(
            room(small, small - vec2(BAR, BAR), WORK_MIN_HEIGHT).0,
            vec2(WORK_MIN_WIDTH, WORK_MIN_HEIGHT),
            "both minimums"
        );
    }

    #[test]
    fn a_window_just_wide_enough_scrolls_both_ways_once_the_bar_takes_its_width() {
        let edge = vec2(WORK_MIN_WIDTH + BAR / 2.0, WORK_MIN_HEIGHT - 1.0);

        assert_eq!(
            room(edge, edge - vec2(BAR, BAR), WORK_MIN_HEIGHT).0,
            vec2(WORK_MIN_WIDTH, WORK_MIN_HEIGHT),
            "the bar of the vertical scrolling makes it scroll sideways too"
        );
    }
}
