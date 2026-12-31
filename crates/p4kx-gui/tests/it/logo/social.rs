// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::{Align2, Color32, CornerRadius, Rect, TextureOptions, Ui, pos2, vec2};
use egui_kittest::Harness;
use flieder_egui::appearance;
use flieder_egui::design::{Mode, Palette};
use p4kx_gui::theme::tokens::{Weight, font};
use p4kx_gui::theme::{self, logo};

use super::{TestResult, Variant, design, renderer, save};

fn draw(ui: &Ui, side: u16, texture: &mut Option<egui::TextureHandle>) {
    let area = ui.ctx().content_rect();
    let palette = Palette::brand(Mode::Dark);
    let painter = ui.painter();
    painter.rect_filled(area, CornerRadius::ZERO, appearance::colour(palette.canvas));
    let mark = texture.get_or_insert_with(|| {
        ui.ctx().load_texture(
            "social-mark",
            logo::image(Variant::Mark, u32::from(side)),
            TextureOptions::LINEAR,
        )
    });
    let side = f32::from(side);
    let gap = side / 7.0;
    let violet = appearance::colour(palette.accent);
    let text = painter.layout_no_wrap("P4KX".into(), font(side * 0.6, Weight::Bold), violet);
    let wide = area.width() > area.height();
    let offset = if wide {
        vec2(gap + text.size().x, 0.0)
    } else {
        vec2(0.0, gap + text.size().y)
    };
    let mark_centre = area.center() - offset / 2.0;
    let rect = Rect::from_center_size(mark_centre, vec2(side, side));
    let anchor = if wide {
        Align2::LEFT_CENTER
    } else {
        Align2::CENTER_TOP
    };
    let origin = if wide {
        rect.right_center() + vec2(gap, 0.0)
    } else {
        rect.center_bottom() + vec2(0.0, gap)
    };
    let title = anchor.anchor_size(origin, text.size());
    let safe = area.shrink(area.width().min(area.height()) / 10.0);
    assert!(
        safe.contains_rect(rect.union(title)),
        "clear space for {area:?}"
    );
    painter.image(
        mark.id(),
        rect,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );
    painter.galley(title.min, text, violet);
}

#[test]
fn the_product_fits_wide_square_and_portrait_previews() -> TestResult {
    for (name, width, height, side) in [
        ("preview", 1280_u16, 640_u16, 300),
        ("square", 1080, 1080, 400),
        ("portrait", 1080, 1350, 480),
    ] {
        let Some(renderer) = renderer() else {
            return Ok(());
        };
        let mut texture = None;
        let mut harness = Harness::builder()
            .with_context_setup(theme::apply)
            .with_size([f32::from(width), f32::from(height)])
            .with_pixels_per_point(1.0)
            .renderer(renderer)
            .build_ui(move |ui| draw(ui, side, &mut texture));
        harness.run_steps(3);
        let image = harness.render()?;
        assert_eq!(
            image.dimensions(),
            (u32::from(width), u32::from(height)),
            "{name}"
        );
        let canvas = appearance::colour(Palette::brand(Mode::Dark).canvas);
        assert_eq!(image.get_pixel(2, 2).0, canvas.to_array(), "{name} canvas");
        let lime = theme::palette::BRAND_CROSS.to_array();
        assert!(
            image.pixels().any(|pixel| pixel.0 == lime),
            "{name} lacks the product mark"
        );
        let file = design(&format!("p4kx-social-{name}.png"));
        if std::env::var_os("P4KX_WRITE_LOGO_ASSETS").is_some() {
            save(&file, image.width(), image.height(), image.as_raw())?;
        }
        let (width, height, rgba) = super::decode(&std::fs::read(file)?)?;
        assert_eq!((width, height), image.dimensions(), "{name} file");
        assert!(
            rgba.as_chunks::<4>().0.contains(&lime),
            "{name} file lacks the lime X"
        );
    }
    Ok(())
}
