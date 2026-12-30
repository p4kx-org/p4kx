// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;
use std::time::Duration;

use egui::emath::Numeric;
use egui::{Align, Id, Layout, Role, ScrollArea, Sense, Ui, UiBuilder, WidgetInfo, vec2};
use flieder_egui::{
    ControlLayout,
    design::ControlRole,
    inputs::{Change, Scale},
    preview::{self, Timeline, Transport},
};

use super::audio_controls::clock;
use super::search::eyebrow;
use super::{aim_controls, model_view};
use crate::theme::desktop::row_height;
use crate::theme::ink;
use crate::theme::model_metrics::{MODEL_ANIMATIONS_WIDTH, MODEL_BONE_STROKE, MODEL_OVERLAY_GAP};
use crate::viewer::Look;
use crate::widgets::slider::Steps;
use crate::widgets::text::{line, paint_left};
use crate::widgets::toggle::checkbox;
use crate::{Camera, Control, Language, ModelText, Playback, Scene, Texts};
use flieder_egui::selection::{Row, RowEvent};

const TENTH: Duration = Duration::from_millis(100);
const SEEK_STEP: f32 = 1.0;
const SEEK_PAGE: f32 = 5.0;

/// What the 3D view and the controls of the Model tab ask for in one frame.
#[derive(Debug, Default)]
pub(super) struct ViewerAsk {
    pub(super) camera: Option<Camera>,
    pub(super) control: Option<Control>,
}

/// Shows the 3D view of `scene` seen by `camera` with the skeleton over it when `playback` asks
/// for it, under it the bar with the playback controls, and beside it the list of animations the
/// model has.
pub(super) fn view(
    ui: &mut Ui,
    texts: &Texts,
    path: &str,
    (scene, camera): (&Arc<Scene>, &Camera),
    playback: Option<&Playback>,
) -> ViewerAsk {
    let Some(playback) = playback else {
        let camera = model_view::viewport(
            ui,
            texts,
            path,
            (scene, camera),
            (Look::default(), 0.0),
            None,
        );
        return ViewerAsk {
            camera,
            control: None,
        };
    };
    aim_controls::with_room(ui, playback, |ui| {
        interactive(ui, texts, path, (scene, camera), playback)
    })
}

fn interactive(
    ui: &mut Ui,
    texts: &Texts,
    path: &str,
    (scene, camera): (&Arc<Scene>, &Camera),
    playback: &Playback,
) -> ViewerAsk {
    let look = Look {
        pose: Some(Arc::clone(playback.pose())),
        bones: playback
            .shows_skeleton()
            .then(|| MODEL_BONE_STROKE * ui.ctx().pixels_per_point()),
    };
    let listed = playback.choices() > 0;
    let total = ui.available_size();
    let side = if listed {
        MODEL_ANIMATIONS_WIDTH + MODEL_OVERLAY_GAP
    } else {
        0.0
    };
    let column = Layout::top_down(Align::Min);
    let mut ask = ViewerAsk::default();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = vec2(MODEL_OVERLAY_GAP, 0.0);
        let width = (total.x - side).max(1.0);
        ui.allocate_ui_with_layout(vec2(width, total.y), column, |ui| {
            let reserve = controls_height(ui, playback);
            let below = ui.max_rect().with_min_y(ui.max_rect().bottom() - reserve);
            let target = playback
                .aim_motion()
                .and_then(|motion| motion.target(playback.fraction()));
            ask.camera = model_view::viewport(
                ui,
                texts,
                path,
                (scene, camera),
                (look, reserve + MODEL_OVERLAY_GAP),
                target,
            );
            ask.control = ui
                .scope_builder(UiBuilder::new().max_rect(below).layout(column), |ui| {
                    bar(ui, texts, playback)
                })
                .inner;
        });
        if listed {
            ui.allocate_ui_with_layout(vec2(MODEL_ANIMATIONS_WIDTH, total.y), column, |ui| {
                ask.control = list(ui, texts, playback).or(ask.control);
            });
        }
    });
    ask
}

pub(super) fn controls_height(ui: &Ui, playback: &Playback) -> f32 {
    let target = ControlLayout::new(ui, ControlRole::Action).minimum;
    let labels = 2.0 * ui.text_style_height(&egui::TextStyle::Body);
    let slider = target.x.max(target.y) + labels;
    let mut height = target.y;
    if playback.choices() > 0 && (playback.can_play() || playback.selected_aim().is_none()) {
        height += target.y + slider;
    }
    if playback.selected_aim().is_some() {
        height += slider;
    }
    height
}

#[derive(Clone)]
struct Labels {
    play: Arc<str>,
    pause: Arc<str>,
    position: Arc<str>,
    looping: Arc<str>,
    skeleton: Arc<str>,
    animations: Arc<str>,
    bind_pose: Arc<str>,
}

fn labels(ui: &Ui, texts: &Texts) -> Labels {
    let id = Id::unique("p4kx-model-playback-labels");
    let language = texts.language();
    if let Some((cached, labels)) = ui.data(|data| data.get_temp::<(Language, Labels)>(id))
        && cached == language
    {
        return labels;
    }
    let get = |text: ModelText| Arc::<str>::from(texts.get(text));
    let labels = Labels {
        play: get(ModelText::Play),
        pause: get(ModelText::Pause),
        position: get(ModelText::Position),
        looping: get(ModelText::Loop),
        skeleton: get(ModelText::Skeleton),
        animations: get(ModelText::Animations),
        bind_pose: get(ModelText::BindPose),
    };
    ui.data_mut(|data| data.insert_temp(id, (language, labels.clone())));
    labels
}

fn bar(ui: &mut Ui, texts: &Texts, playback: &Playback) -> Option<Control> {
    let labels = labels(ui, texts);
    let mut control = if playback.selected_aim().is_some() {
        ui.horizontal_top(|ui| aim_controls::show(ui, texts, playback))
            .inner
    } else {
        None
    };
    ui.horizontal(|ui| {
        let mut shown = playback.shows_skeleton();
        if checkbox(ui, &mut shown, &labels.skeleton).changed() {
            control = Some(Control::Skeleton(shown));
        }
        if playback.can_play() {
            control = aim_controls::processing(ui, texts, playback).or(control);
        }
    });
    if playback.choices() == 0 || (!playback.can_play() && playback.selected_aim().is_some()) {
        return control;
    }
    ui.add_enabled_ui(playback.can_play(), |ui| {
        transport(ui, texts, playback, &labels)
    })
    .inner
    .or(control)
}

fn transport(ui: &mut Ui, texts: &Texts, playback: &Playback, labels: &Labels) -> Option<Control> {
    let id = ui.make_persistent_id(("model-time", playback.selected()));
    let playing = playback.is_playing();
    let toggle = if playing { &labels.pause } else { &labels.play };
    let duration = playback.duration();
    let value = playback.fraction();
    let jump = steps(duration).jump(ui, id.with("time"), value);
    let scale = Scale::try_new(0.0..=1.0, 0.001).ok()?;
    let format = |fraction: f64| {
        texts.format(
            ModelText::Time,
            &[
                (
                    "position",
                    clock(tenths(duration * f32::from_f64(fraction)), true).into(),
                ),
                ("duration", clock(tenths(duration), true).into()),
            ],
        )
    };
    let timeline = Timeline {
        name: &labels.position,
        scale,
        position: f64::from(value),
        format: &format,
        seekable: duration > 0.0,
    };
    match preview::Playback::new(id, toggle, &labels.looping).show(
        ui,
        playing,
        playback.is_looping(),
        Some(timeline),
    ) {
        Some(Transport::Play(_)) => Some(Control::Toggle),
        Some(Transport::Repeat(enabled)) => Some(Control::Loop(enabled)),
        Some(Transport::Seek(Change::Commit { value, .. })) => {
            Some(Control::Seek(f32::from_f64(value)))
        }
        _ => jump.map(Control::Seek),
    }
}

fn steps(duration: f32) -> Steps {
    let fraction = |seconds: f32| {
        if duration > 0.0 {
            (seconds / duration).min(1.0)
        } else {
            1.0
        }
    };
    Steps {
        step: fraction(SEEK_STEP),
        page: fraction(SEEK_PAGE),
    }
}

fn tenths(seconds: f32) -> Duration {
    let tenths = (seconds.max(0.0) * 10.0).floor();
    TENTH.mul_f32(tenths)
}

fn list(ui: &mut Ui, texts: &Texts, playback: &Playback) -> Option<Control> {
    let labels = labels(ui, texts);
    let mut control = None;
    if playback.aim_failed() {
        ui.colored_label(ink::error(), texts.get(ModelText::AimFailed));
    }
    let heading = line(ui, eyebrow(&labels.animations), ui.available_width());
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), heading.size().y), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Heading, true, labels.animations.as_ref()));
    paint_left(ui, rect, heading, ink::muted());
    let rows = playback.choices() + 1;
    ScrollArea::vertical()
        .id_salt("p4kx-model-animations")
        .auto_shrink([false, false])
        .show_rows(ui, row_height(), rows, |ui, range| {
            for row in range {
                let animation = row.checked_sub(1);
                let name = animation
                    .map_or_else(|| Some(labels.bind_pose.as_ref()), |at| playback.name(at));
                let text = name.unwrap_or_default();
                if playback.can_play()
                    && animation.is_some_and(|at| at >= playback.animations().len())
                {
                    let mut enabled = playback.selected_aim() == animation;
                    if checkbox(ui, &mut enabled, text).changed() {
                        control = Some(if enabled {
                            Control::Select(animation)
                        } else {
                            Control::ClearAim
                        });
                    }
                } else if Row::new(ui.make_persistent_id(("animation", row)), text)
                    .show(ui, playback.selected() == animation)
                    == Some(RowEvent::Select)
                {
                    control = Some(Control::Select(animation));
                }
            }
        });
    control
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{steps, tenths};

    #[test]
    fn the_time_shown_is_cut_to_a_tenth_of_a_second() {
        assert_eq!(
            tenths(1.299),
            Duration::from_millis(1200),
            "cut, not rounded"
        );
        assert_eq!(tenths(-1.0), Duration::ZERO, "never before the start");
    }

    #[test]
    fn the_keys_move_the_position_by_a_second_and_a_page_by_five() {
        let ten = steps(10.0);

        assert!((ten.step - 0.1).abs() < 1.0e-6, "a second of ten");
        assert!((ten.page - 0.5).abs() < 1.0e-6, "five seconds of ten");
        assert!(
            (steps(0.5).step - 1.0).abs() < 1.0e-6,
            "a short animation takes the whole"
        );
        assert!((steps(0.0).page - 1.0).abs() < 1.0e-6, "no length");
    }
}
