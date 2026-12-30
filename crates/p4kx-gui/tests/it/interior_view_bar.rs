// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The bar under the 3D view at the default window size, 1280 by 800: the status row has the
//! whole width, in the state that builds the Interior and in the state with assembly notices.
//!
//! The tests need a graphics adapter, a software one is enough, and return early without one.
//! `P4KX_RENDER_DIR` names a folder the rendered windows are written to as PNG files.

use crate::entity_picking::TestResult;
use crate::interior_view_render::{built, hull_window, serial, view};
use crate::rendering::{Window, rendered, rendered_now, view_pixels};
use crate::waiting::wait_for;

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use p4kx_gui::{AssemblyView, Hold, Language, LoadoutSession, Model, ViewStage};

const DEFAULT: [f32; 2] = [1280.0, 800.0];

fn view_mut(window: &mut Window) -> Result<&mut AssemblyView, &'static str> {
    window
        .harness
        .state_mut()
        .entities_mut()
        .loadout_mut()
        .map(LoadoutSession::assembly_mut)
        .ok_or("no Loadout")
}

fn stage(model: &Model) -> Option<ViewStage> {
    view(model)
        .and_then(AssemblyView::progress)
        .map(|progress| progress.stage)
}

/// Holds the Interior step of the next build and asks for the Interior again, then steps the
/// window until a frame drew the stage that reads it, with `stage_text` in the frame.
fn hold_the_interior_stage(
    window: &mut Window,
    stage_text: &str,
) -> Result<Hold, Box<dyn std::error::Error>> {
    let hold = view_mut(window)?.hold_interior();
    let next = u32::from(view_mut(window)?.lod() == 0);
    view_mut(window)?.set_lod(next);
    wait_for(
        &mut window.harness,
        "the Interior stage of the build",
        |harness| {
            stage(harness.state()) == Some(ViewStage::Interior)
                && harness.query_by_label_contains(stage_text).is_some()
        },
    )?;
    window.harness.run_steps(2);
    Ok(hold)
}

#[test]
fn the_lod_controls_follow_the_saved_size_at_desktop_scale() -> TestResult {
    use p4kx_settings::{Appearance, ControlDensity};

    let Some(mut window) = hull_window(Language::German, [2400.0, 1350.0])? else {
        return Ok(());
    };
    let scale = 1.5;
    window.harness.set_pixels_per_point(scale);
    for (density, pixels, name, touch) in [
        (ControlDensity::Compact, 42.0, "detail-compact.png", false),
        (
            ControlDensity::Comfortable,
            54.0,
            "detail-comfortable.png",
            false,
        ),
        (
            ControlDensity::Touch,
            54.0,
            "detail-desktop-saved-touch.png",
            false,
        ),
        (ControlDensity::Touch, 72.0, "detail-touch.png", true),
    ] {
        if touch {
            window.harness.event(egui::Event::Touch {
                device_id: egui::TouchDeviceId(1),
                id: egui::TouchId(1),
                phase: egui::TouchPhase::Start,
                pos: egui::pos2(1.0, 1.0),
                force: None,
            });
        }
        window.harness.state_mut().set_appearance(Appearance {
            density,
            ..Appearance::default()
        });
        window.harness.run_steps(4);
        rendered(&mut window, name)?;
        let mut edge = None;
        for digit in ["0", "1", "2", "3"] {
            let item = window
                .harness
                .get_by_role_and_label(Role::RadioButton, digit);
            let bounds = item.rect();
            assert_eq!(
                bounds.size() * scale,
                egui::Vec2::splat(pixels),
                "{density:?} {digit}"
            );
            if let Some(right) = edge {
                assert_eq!(bounds.left(), right, "{density:?} {digit}");
            }
            edge = Some(bounds.right());
        }
    }
    Ok(())
}

#[test]
fn the_building_state_shows_its_stage_and_stop_in_the_whole_width() -> TestResult {
    for (language, stage_text, stop, name) in [
        (
            Language::BritishEnglish,
            "Reading the Interior",
            "Stop",
            "interior-bar-building-en-GB.png",
        ),
        (
            Language::German,
            "Interior wird gelesen",
            "Abbrechen",
            "interior-bar-building-de-DE.png",
        ),
    ] {
        let Some(mut window) = hull_window(language, DEFAULT)? else {
            return Ok(());
        };
        view_mut(&mut window)?.set_interior(true);
        let before = serial(window.harness.state());
        built(&mut window, before)?;

        let hold = hold_the_interior_stage(&mut window, stage_text)?;
        let text = window.harness.get_by_label_contains(stage_text).rect();
        let button = window
            .harness
            .get_by_role_and_label(Role::Button, stop)
            .rect();
        let canvas = window.harness.get_by_role(Role::Canvas).rect();
        rendered_now(&mut window, name)?;
        drop(hold);

        assert!(text.width() > 150.0, "the stage text keeps room: {text:?}");
        assert!(
            button.right() <= canvas.right() + 1.0 && text.left() >= canvas.left() - 1.0,
            "inside the frame of the view: {text:?} {button:?} in {canvas:?}"
        );
    }
    Ok(())
}

#[test]
fn the_issues_state_shows_its_whole_text_in_the_status_row() -> TestResult {
    for (language, issues, name) in [
        (
            Language::BritishEnglish,
            "Assembly notices",
            "interior-bar-issues-en-GB.png",
        ),
        (
            Language::German,
            "Modellhinweise",
            "interior-bar-issues-de-DE.png",
        ),
    ] {
        let Some(mut window) = hull_window(language, DEFAULT)? else {
            return Ok(());
        };
        view_mut(&mut window)?.set_interior(true);
        let before = serial(window.harness.state());
        built(&mut window, before)?;
        assert!(
            view(window.harness.state()).is_some_and(|view| view.issues() > 0),
            "the sample Interior has assembly notices"
        );

        rendered(&mut window, name)?;

        let text = window.harness.get_by_label_contains(issues).rect();
        let canvas = view_pixels(&window.harness);
        assert!(text.width() > 100.0, "the text keeps room: {text:?}");
        assert!(
            text.right() <= f32::from(u16::try_from(canvas[2])?) + 1.0,
            "inside the frame of the view: {text:?} in {canvas:?}"
        );
    }
    Ok(())
}
