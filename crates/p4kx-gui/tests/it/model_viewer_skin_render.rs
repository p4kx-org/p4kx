// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The skinned model and its skeleton drawn by wgpu, rendered headless by `egui_kittest`.
//!
//! The tests need a graphics adapter, a software one is enough, and return early without one.
//! `P4KX_RENDER_DIR` names a folder the rendered windows are written to as PNG files.

use crate::model_viewer_playback::site;
use crate::rendering::{
    Window, pixel, render_state_without_skinning, rendered, view_pixels, window_at, window_on,
};
use crate::viewing::{TestResult, model_preview, select};

use egui_kittest::kittest::Queryable;
use p4kx_gui::{Language, ModelPreview};

type Image = (u32, u32, Vec<u8>);

fn skinned(language: Language) -> Result<Option<Window>, Box<dyn std::error::Error>> {
    let Some(mut window) = window_at(language, site())? else {
        return Ok(None);
    };
    select(&mut window.harness, "arm.skin")?;
    window.harness.run_steps(3);
    let [_, top, _, bottom] = view_pixels(&window.harness);
    if bottom - top < 150 {
        return Err(format!("the view is {} points high, below 150", bottom - top).into());
    }
    Ok(Some(window))
}

fn differing(first: &Image, second: &Image, view: [u32; 4]) -> usize {
    let [left, top, right, bottom] = view;
    (top..bottom)
        .flat_map(|row| (left..right).map(move |column| (column, row)))
        .filter(|&(column, row)| {
            pixel(&first.2, first.0, column, row) != pixel(&second.2, second.0, column, row)
        })
        .count()
}

fn orange(image: &Image, view: [u32; 4]) -> usize {
    let [left, top, right, bottom] = view;
    let accent = p4kx_gui::theme::style().visuals.hyperlink_color;
    let near = |value: u8, want: u8| value.abs_diff(want) <= 8;
    (top..bottom)
        .flat_map(|row| (left..right).map(move |column| (column, row)))
        .filter(|&(column, row)| {
            let [red, green, blue] = pixel(&image.2, image.0, column, row);
            near(red, accent.r()) && near(green, accent.g()) && near(blue, accent.b())
        })
        .count()
}

#[test]
fn the_pose_of_an_animation_changes_the_picture_and_a_pause_keeps_it() -> TestResult {
    let Some(mut window) = skinned(Language::BritishEnglish)? else {
        return Ok(());
    };
    let bound = rendered(&mut window, "skin-bind-pose.png")?;
    let view = view_pixels(&window.harness);

    window.harness.get_by_label("slow").click();
    window.harness.run_steps(2);
    window.harness.get_by_label("Pause").click();
    window.harness.run_steps(2);
    window
        .harness
        .state_mut()
        .viewer_playback_mut()
        .ok_or("no playback")?
        .apply(p4kx_gui::Control::Seek(1.0));
    window.harness.run_steps(2);
    let posed = rendered(&mut window, "skin-posed.png")?;

    assert!(
        differing(&bound, &posed, view) > 200,
        "the skinned tip moved on the GPU: {} pixels differ",
        differing(&bound, &posed, view)
    );
    let passes = window.report.passes();
    for _ in 0..5 {
        rendered(&mut window, "skin-held.png")?;
    }
    assert_eq!(
        window.report.passes(),
        passes,
        "a held pose is not drawn again"
    );
    Ok(())
}

#[test]
fn a_playing_animation_draws_a_new_picture_every_frame() -> TestResult {
    let Some(mut window) = skinned(Language::BritishEnglish)? else {
        return Ok(());
    };
    window.harness.get_by_label("slow").click();
    window.harness.run_steps(2);
    let passes = window.report.passes();

    for round in 0..5 {
        rendered(&mut window, &format!("skin-playing-{round}.png"))?;
    }

    assert!(
        window.report.passes() >= passes + 4,
        "drawn while playing: {} then {}",
        passes,
        window.report.passes()
    );
    assert_eq!(window.report.uploads(), 1, "the mesh is uploaded once");
    Ok(())
}

#[test]
fn the_skeleton_is_drawn_over_the_model_when_switched_on() -> TestResult {
    for (language, name, label) in [
        (
            Language::BritishEnglish,
            "skin-skeleton-en-GB.png",
            "Skeleton",
        ),
        (Language::German, "skin-skeleton-de-DE.png", "Skelett"),
    ] {
        let Some(mut window) = skinned(language)? else {
            return Ok(());
        };
        let without = rendered(&mut window, "skin-without-skeleton.png")?;
        let view = view_pixels(&window.harness);
        assert_eq!(orange(&without, view), 0, "no overlay yet in {view:?}");

        window.harness.get_by_label(label).click();
        window.harness.run_steps(2);
        let with = rendered(&mut window, name)?;

        assert!(
            orange(&with, view) > 8,
            "the bone is drawn in the accent colour: {} pixels",
            orange(&with, view)
        );
        window.harness.get_by_label(label).click();
        window.harness.run_steps(2);
        let hidden = rendered(&mut window, "skin-skeleton-hidden.png")?;
        assert_eq!(orange(&hidden, view), 0, "gone again");
    }
    Ok(())
}

#[test]
fn the_skeleton_buffers_are_released_with_the_model() -> TestResult {
    let Some(mut window) = skinned(Language::BritishEnglish)? else {
        return Ok(());
    };
    rendered(&mut window, "skin-buffers.png")?;
    assert_eq!(
        window.report.buffers(),
        6,
        "vertices, indices, bone matrices, bones, overlay look and weights"
    );

    select(&mut window.harness, "cube.cgf")?;
    rendered(&mut window, "cube-after-skin.png")?;

    assert_eq!(
        window.report.buffers(),
        2,
        "nothing is left of the skeleton"
    );
    let preview = model_preview(window.harness.state());
    assert!(
        preview.is_some_and(|preview| ModelPreview::playback(preview).is_none()),
        "and the cube has no playback"
    );
    Ok(())
}

#[test]
fn a_device_that_refuses_skinning_shows_the_model_without_inert_controls() -> TestResult {
    let Some(mut window) = window_on(
        render_state_without_skinning(),
        Language::BritishEnglish,
        site(),
    )?
    else {
        return Ok(());
    };
    select(&mut window.harness, "arm.skin")?;
    window.harness.run_steps(4);
    rendered(&mut window, "skin-refused.png")?;
    window.harness.run_steps(3);
    let image = rendered(&mut window, "skin-refused.png")?;
    let view = view_pixels(&window.harness);

    let serial = model_preview(window.harness.state())
        .and_then(ModelPreview::scene)
        .map(|scene| scene.serial())
        .ok_or("no scene")?;
    assert_eq!(
        window.report.skeleton_held(serial),
        Some(false),
        "the device holds no skeleton"
    );
    for label in ["Skeleton", "Play", "Loop", "Animations", "Bind pose"] {
        assert!(
            window.harness.query_by_label(label).is_none(),
            "{label} is not shown"
        );
    }
    assert!(
        window.harness.state_mut().viewer_playback_mut().is_none(),
        "nothing advances the playback"
    );
    assert_eq!(orange(&image, view), 0, "no overlay");
    let passes = window.report.passes();
    for _ in 0..4 {
        rendered(&mut window, "skin-refused.png")?;
    }
    assert_eq!(window.report.passes(), passes, "the picture is drawn once");
    Ok(())
}

#[test]
fn the_parts_of_a_static_model_move_with_the_helper_bones_that_drive_them() -> TestResult {
    let Some(mut window) = window_at(Language::BritishEnglish, site())? else {
        return Ok(());
    };
    select(&mut window.harness, "door.cga")?;
    window.harness.run_steps(3);
    let bound = rendered(&mut window, "door-bind-pose.png")?;
    let view = view_pixels(&window.harness);

    window.harness.get_by_label("slow").click();
    window.harness.run_steps(2);
    window.harness.get_by_label("Pause").click();
    window.harness.run_steps(2);
    window
        .harness
        .state_mut()
        .viewer_playback_mut()
        .ok_or("no playback")?
        .apply(p4kx_gui::Control::Seek(1.0));
    window.harness.run_steps(2);
    let posed = rendered(&mut window, "door-posed.png")?;

    assert!(
        differing(&bound, &posed, view) > 200,
        "the door swung on the GPU: {} pixels differ",
        differing(&bound, &posed, view)
    );
    Ok(())
}

#[test]
fn a_static_model_with_bones_draws_its_skeleton_with_the_weights_of_its_parts() -> TestResult {
    let Some(mut window) = window_at(Language::BritishEnglish, site())? else {
        return Ok(());
    };
    select(&mut window.harness, "door.cga")?;
    window.harness.run_steps(3);
    let view = view_pixels(&window.harness);
    window.harness.get_by_label("Skeleton").click();
    window.harness.run_steps(2);

    let image = rendered(&mut window, "door-skeleton.png")?;

    assert_eq!(
        window.report.buffers(),
        6,
        "vertices, indices, bone matrices, bones, overlay look and the weights of the part"
    );
    assert!(orange(&image, view) > 3, "the helper bones are drawn");
    Ok(())
}

#[test]
fn aim_directions_move_the_standalone_skeleton() -> TestResult {
    let Some(mut window) = window_at(Language::German, crate::model_aim::site())? else {
        return Ok(());
    };
    select(&mut window.harness, "actor.chr")?;
    window.harness.get_by_label("test_aimposes.aim").click();
    window.harness.run_steps(3);
    let view = view_pixels(&window.harness);
    let centre = rendered(&mut window, "aim-centre.png")?;
    assert!(orange(&centre, view) > 8);
    let direction = p4kx_extraction::model::AimDirection::new(22.5, 0.0).ok_or("yaw")?;
    window
        .harness
        .state_mut()
        .viewer_playback_mut()
        .ok_or("no playback")?
        .apply(p4kx_gui::Control::Aim(direction));
    window.harness.run_steps(3);
    let left = rendered(&mut window, "aim-left.png")?;
    assert!(differing(&centre, &left, view) > 20);
    Ok(())
}

#[test]
fn a_device_without_skinning_explains_the_missing_standalone_preview() -> TestResult {
    let Some(mut window) = window_on(
        render_state_without_skinning(),
        Language::BritishEnglish,
        crate::model_aim::site(),
    )?
    else {
        return Ok(());
    };
    select(&mut window.harness, "actor.chr")?;
    rendered(&mut window, "aim-refused.png")?;
    window.harness.run_steps(3);
    rendered(&mut window, "aim-refused.png")?;
    assert!(
        window
            .harness
            .query_by_label("This graphics device cannot display the skeleton.")
            .is_some()
    );
    assert!(window.harness.query_by_label("test_aimposes.aim").is_none());
    assert!(window.harness.state_mut().viewer_playback_mut().is_none());
    Ok(())
}

#[test]
fn aim_target_controls_render_beside_timed_playback() -> TestResult {
    let Some(mut window) = window_at(Language::German, crate::model_aim::moving())? else {
        return Ok(());
    };
    select(&mut window.harness, "actor.chr")?;
    for label in [
        "walk",
        "test_aimposes.aim",
        "Ziel verfolgen",
        "Bewegen",
        "Glätten (200 ms)",
        "AIM-IK",
    ] {
        window.harness.get_by_label(label).click();
        window.harness.run_steps(3);
    }
    window.harness.get_by_label("Skelett").click();
    window.harness.run_steps(3);
    assert!(
        !window
            .harness
            .state_mut()
            .viewer_playback_mut()
            .ok_or("playback")?
            .shows_skeleton()
    );
    let image = rendered(&mut window, "aim-tracking.png")?;
    assert!(orange(&image, view_pixels(&window.harness)) > 8);
    assert!(window.harness.query_by_label("Endpunkt").is_some());
    window.harness.set_size(egui::vec2(640.0, 800.0));
    window.harness.run_steps(4);
    rendered(&mut window, "aim-narrow.png")?;
    for label in ["X", "Y", "Z"] {
        let slider = window.harness.get_by_label(label);
        assert!(
            slider.rect().width() >= p4kx_gui::theme::desktop::SLIDER_HIT_HEIGHT,
            "{label}"
        );
    }
    Ok(())
}
