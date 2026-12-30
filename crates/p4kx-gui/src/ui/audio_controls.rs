// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::Duration;

use egui::{Key, Ui};
use flieder_egui::i18n::FluentValue;
use flieder_egui::{Action, preview};

use super::audio_preview::AudioAction;
use crate::theme::desktop::{AUDIO_CONTROL_GAP, SLIDER_WIDTH};
use crate::theme::ink;
use crate::widgets::slider::{self, Steps};
use crate::{AudioText, Player, Texts};

const POSITION_REFRESH: Duration = Duration::from_millis(100);
const SEEK_STEP: Duration = Duration::from_secs(5);
const SEEK_PAGE: Duration = Duration::from_secs(30);
const VOLUME: Steps = Steps {
    step: 0.1,
    page: 0.25,
};

/// Shows the playback controls of `player` at `volume`: play or pause, the time, the position
/// and the volume. Space plays or pauses while no other control has the focus. Returns what the
/// user did.
pub(super) fn controls(
    ui: &mut Ui,
    texts: &Texts,
    serial: u64,
    player: &Player,
    volume: f32,
) -> Option<AudioAction> {
    let id = ui.make_persistent_id(("audio", serial));
    let toggle = texts.get(if player.is_playing() {
        AudioText::Pause
    } else {
        AudioText::Play
    });
    let button = Action::toolbar(id.with("play"), &toggle);
    let inline =
        2.0f32.mul_add(SLIDER_WIDTH + AUDIO_CONTROL_GAP, button.width(ui)) <= ui.available_width();
    let group = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.x = AUDIO_CONTROL_GAP;
        let play = ui.add(button).clicked();
        let (focused, action) = tracks(ui, texts, player, volume, id, inline);
        (play, focused, action)
    };
    let (play, track_focused, mut action) = if inline {
        ui.horizontal(group)
    } else {
        ui.vertical(group)
    }
    .inner;
    let space = ui.input(|i| i.key_pressed(Key::Space))
        && !ui.ctx().egui_wants_keyboard_input()
        && (ui.memory(egui::Memory::focused).is_none() || track_focused);
    if play || (space && action.is_none()) {
        action = Some(AudioAction::Toggle);
    }
    if let Some(reason) = player.failure() {
        let reason = ("reason", FluentValue::from(reason.to_owned()));
        let text = texts.format(AudioText::OutputFailed, &[reason]);
        ui.colored_label(ink::error(), text);
    }
    if player.is_playing() {
        ui.ctx().request_repaint_after(POSITION_REFRESH);
    }
    action
}

fn tracks(
    ui: &mut Ui,
    texts: &Texts,
    player: &Player,
    volume: f32,
    id: egui::Id,
    inline: bool,
) -> (bool, Option<AudioAction>) {
    let time = id.with("position");
    let level = id.with("volume");
    let mut track_focused = false;
    let mut action = None;
    let volume_name = texts.get(AudioText::Volume);
    let remaining = ui.available_size_before_wrap().x;
    let width = if inline {
        (remaining - ui.spacing().item_spacing.x - SLIDER_WIDTH).max(SLIDER_WIDTH)
    } else {
        ui.available_width()
    };
    if !player.duration().is_zero() {
        ui.vertical(|ui| {
            ui.set_width(width);
            let track = seek(ui, time, texts, player);
            track_focused |= track.focused;
            action = track.value.map(AudioAction::Seek);
        });
    }
    ui.vertical(|ui| {
        ui.set_width(if inline { SLIDER_WIDTH } else { width });
        let track = slider::seek(ui, level, &volume_name, volume, VOLUME, |v| {
            format!("{:.0} %", v * 100.0)
        });
        track_focused |= track.focused;
        if let Some(value) = track.value {
            action = Some(AudioAction::Volume(value));
        }
    });
    (track_focused, action)
}

fn seek(ui: &mut Ui, time: egui::Id, texts: &Texts, player: &Player) -> slider::Seek {
    let duration = player.duration();
    let position = texts.get(AudioText::Position);
    let format = |fraction| {
        texts.format(
            AudioText::Time,
            &[
                ("position", clock(duration.mul_f64(fraction), false).into()),
                ("duration", clock(duration, false).into()),
            ],
        )
    };
    slider::seek(
        ui,
        time,
        &position,
        player.fraction(),
        steps(player),
        format,
    )
}

fn steps(player: &Player) -> Steps {
    let duration = player.duration().as_secs_f32();
    let fraction = |step: Duration| {
        if duration > 0.0 {
            (step.as_secs_f32() / duration).min(1.0)
        } else {
            1.0
        }
    };
    Steps {
        step: fraction(SEEK_STEP),
        page: fraction(SEEK_PAGE),
    }
}

/// Formats time with optional millisecond precision.
pub(super) fn clock(time: Duration, precise: bool) -> String {
    let whole = preview::clock(time.as_secs());
    let whole = whole.strip_prefix('0').unwrap_or(&whole);
    if precise {
        format!("{whole}.{:03}", time.subsec_millis())
    } else {
        whole.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::clock;

    #[test]
    fn the_clock_shows_minutes_and_seconds_and_hours_once_reached() {
        assert_eq!(clock(Duration::from_millis(65_432), false), "1:05", "short");
        assert_eq!(
            clock(Duration::from_millis(65_432), true),
            "1:05.432",
            "precise"
        );
        assert_eq!(clock(Duration::from_secs(3_725), false), "1:02:05", "hours");
    }
}
