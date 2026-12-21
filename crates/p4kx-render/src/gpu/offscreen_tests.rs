// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use super::probe::{self, Probe, TEST_ADAPTERS};
use super::{AssemblyDraw, Colours, Frame, Look, OffscreenError, Shading, Subject};
use crate::assembly::{AssemblyScene, colour_samples, synthetic};
use crate::{Camera, DrawList};

const SIZE: [u32; 2] = [96, 64];

pub(super) fn open(test: &str) -> Option<Probe> {
    probe::open(test, TEST_ADAPTERS)
}

pub(super) fn frame(size: [u32; 2]) -> Frame {
    frame_of(size, synthetic::ship())
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a test size is far below the 2^24 an f32 holds exactly"
)]
fn frame_of(size: [u32; 2], scene: AssemblyScene) -> Frame {
    let scene = Arc::new(scene);
    let mut camera = Camera::framing(scene.bounds());
    let aspect = size[0] as f32 / size[1].max(1) as f32;
    camera.fit(aspect);
    let uniforms = camera.uniforms(aspect);
    let hidden = vec![false; scene.parts().len()];
    let list = Arc::new(DrawList::of(
        &scene,
        &hidden,
        &uniforms.view_proj,
        size[1] as f32,
    ));
    Frame {
        subject: Subject::Assembly(AssemblyDraw { scene, list }),
        uniforms,
        size,
        look: Look::default(),
        colours: Colours::default(),
        shading: Shading::Solid,
    }
}

#[test]
fn local_fill_and_front_facing_rectangles_light_the_mesh() {
    let Some(mut gpu) = open("room_lighting") else {
        return;
    };
    let mut render = |scene| {
        gpu.draw(&frame_of(SIZE, scene))
            .expect("frame")
            .rgba()
            .to_vec()
    };
    let plain = render(synthetic::ship());
    let fill = render(synthetic::room_sample(true, 1.0));
    let panel = render(synthetic::room_sample(false, -1.0));
    let back = render(synthetic::room_sample(false, 1.0));
    assert!(
        plain
            .as_chunks::<4>()
            .0
            .iter()
            .zip(fill.as_chunks::<4>().0.iter())
            .any(|(a, b)| b[0] > a[0])
    );
    assert!(
        plain
            .as_chunks::<4>()
            .0
            .iter()
            .zip(panel.as_chunks::<4>().0.iter())
            .any(|(a, b)| b[1] > a[1])
    );
    assert!(
        plain == back,
        "the rectangle must only illuminate its front"
    );
}

#[test]
fn the_ship_is_drawn_into_a_picture_of_the_wanted_size_on_the_background() {
    let Some(mut offscreen) = open("the_ship_is_drawn") else {
        return;
    };

    let Ok(picture) = offscreen.draw(&frame(SIZE)) else {
        panic!("drawing failed");
    };

    assert_eq!([picture.width(), picture.height()], SIZE, "size");
    assert_eq!(
        picture.rgba().len(),
        (SIZE[0] * SIZE[1] * 4) as usize,
        "four bytes a pixel"
    );
    let corner = picture.rgba().get(..4).unwrap_or_default();
    let background = Colours::default().background;
    for (found, wanted) in corner.iter().zip(background) {
        assert!(found.abs_diff(wanted) <= 1, "the corner is the background");
    }
    let drawn = picture
        .rgba()
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|&&pixel| pixel != background)
        .count();
    assert!(drawn > 150, "the ship covers pixels, found {drawn}");
}

#[test]
fn effect_texture_alpha_multiplies_surface_opacity() -> Result<(), Box<dyn std::error::Error>> {
    let Some(mut offscreen) = open("effect_texture_alpha") else {
        return Ok(());
    };
    for shader in ["UIMesh", "VFX_Transparent"] {
        let mut draw = |opacity, alpha| -> Result<_, Box<dyn std::error::Error>> {
            let scene = colour_samples::effect_scene(shader, opacity, alpha)?;
            Ok(offscreen.draw(&frame_of(SIZE, scene))?)
        };
        let full = draw(0.5, 255)?;
        let clear = draw(0.5, 0)?;
        assert!(full.rgba() != clear.rgba(), "visible {shader} overlay");
        let mapped = draw(0.5, 51)?;
        let plain = draw(0.1, 255)?;
        assert!(
            mapped
                .rgba()
                .iter()
                .zip(plain.rgba())
                .all(|(a, b)| a.abs_diff(*b) <= 1),
            "{shader} with 20% map coverage at half opacity should match 10% opacity"
        );
    }
    Ok(())
}

#[test]
fn glass_film_multiplies_linear_tint_and_coverage_among_plain_glass() {
    let Some(mut offscreen) = open("glass_film") else {
        return;
    };
    let tint = [0, 153, 0, 51];
    let film = synthetic::glazed_ship([0.6, 0.8, 0.5, 0.3], Some(tint));
    let plain = synthetic::glazed_ship([0.0, 0.48, 0.0, 0.06], None);
    let actual = offscreen.draw(&frame_of(SIZE, film)).expect("film");
    let expected = offscreen.draw(&frame_of(SIZE, plain)).expect("reference");
    assert!(
        actual
            .rgba()
            .iter()
            .zip(expected.rgba())
            .all(|(a, b)| a.abs_diff(*b) <= 1),
        "a constant film should match its precomputed RGBA at the same depth"
    );
}

#[test]
fn tinted_panes_filter_only_the_selected_channel_on_the_outward_face() {
    let Some(mut offscreen) = open("tinted panes") else {
        return;
    };
    let mut draw = |red, mirrored, reversed| {
        let scene = synthetic::tinted_panes([red, 1.0, 1.0, 0.0], mirrored, reversed);
        offscreen
            .draw(&frame_of(SIZE, scene))
            .expect("tinted glass")
    };
    let plain = draw(1.0, false, false);
    for mirrored in [false, true] {
        let filtered = draw(0.0, mirrored, false);
        let back = draw(0.0, mirrored, true);
        let mut changed = false;
        for (i, &expected) in plain.rgba().iter().enumerate() {
            assert!(back.rgba()[i].abs_diff(expected) <= 1);
            let actual = filtered.rgba()[i];
            if i % 4 == 0 {
                changed |= expected.saturating_sub(actual) > 10;
            } else {
                assert!(actual.abs_diff(expected) <= 1);
            }
        }
        assert!(changed);
    }
}

#[test]
fn panes_show_only_the_outward_face_even_on_mirrored_parts() {
    let Some(mut offscreen) = open("panes") else {
        return;
    };
    let mut draw = |mirror, reverse| {
        offscreen
            .draw(&frame_of(SIZE, synthetic::panes(mirror, reverse)))
            .expect("pane")
    };
    let front = draw(false, false);
    let back = draw(false, true);
    assert!(front.rgba() != back.rgba());
    let clear = synthetic::glazed_ship([0.0; 4], None);
    for (reverse, reference) in [(false, &front), (true, &back)] {
        let mirrored = draw(true, reverse);
        assert!(
            reference
                .rgba()
                .iter()
                .zip(mirrored.rgba())
                .all(|(a, b)| a.abs_diff(*b) <= 1)
        );
    }
    let uncovered = offscreen.draw(&frame_of(SIZE, clear)).expect("hull");
    assert!(
        back.rgba() == uncovered.rgba(),
        "no light from inside faces"
    );
}

#[test]
fn drawing_the_same_frame_again_gives_the_same_picture() {
    let Some(mut offscreen) = open("drawing_the_same_frame_again") else {
        return;
    };
    let frame = frame(SIZE);

    let first = offscreen.draw(&frame).ok();
    let second = offscreen.draw(&frame).ok();

    assert!(first.is_some(), "drawn");
    assert_eq!(first, second, "the second read-back shows the same picture");
}

#[test]
fn an_empty_or_too_large_picture_is_refused() {
    let Some(mut offscreen) = open("an_empty_or_too_large_picture") else {
        return;
    };

    let empty = offscreen.draw(&frame([0, 64]));
    let huge = offscreen.draw(&frame([u32::MAX, 64]));

    assert!(matches!(empty, Err(OffscreenError::Empty)), "empty");
    assert!(
        matches!(huge, Err(OffscreenError::TooLarge { .. })),
        "too large"
    );
}

#[test]
fn a_picture_writes_as_a_png_that_reads_back_the_same() {
    let Some(mut offscreen) = open("a_picture_writes_as_a_png") else {
        return;
    };
    let Ok(picture) = offscreen.draw(&frame(SIZE)) else {
        panic!("drawing failed");
    };

    let mut bytes = Vec::new();
    assert!(picture.write_png(&mut bytes).is_ok(), "encoded");

    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let Ok(mut reader) = decoder.read_info() else {
        panic!("not a PNG");
    };
    let mut pixels = vec![0; reader.output_buffer_size().unwrap_or_default()];
    let info = reader.next_frame(&mut pixels);
    assert!(info.is_ok(), "decoded");
    assert_eq!(pixels, picture.rgba(), "the pixels survive");
}

#[cfg(target_os = "macos")]
#[test]
#[expect(
    clippy::print_stderr,
    reason = "records the Metal adapter identity in the native CI log"
)]
fn the_metal_adapter_draws_and_reads_back_a_frame() -> Result<(), Box<dyn std::error::Error>> {
    let Some(mut offscreen) = open("the_metal_adapter_draws_and_reads_back_a_frame") else {
        return Ok(());
    };
    let picture = offscreen.draw(&frame(SIZE))?;
    assert_eq!(
        [picture.width(), picture.height()],
        SIZE,
        "Metal frame dimensions"
    );
    assert_eq!(
        offscreen.backend(),
        wgpu::Backend::Metal,
        "native Metal backend"
    );
    eprintln!("Metal adapter: {}", offscreen.adapter_name());
    Ok(())
}
