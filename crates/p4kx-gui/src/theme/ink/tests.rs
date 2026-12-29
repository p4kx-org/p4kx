// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{
    Color32, Density, Mode, Palette, Rgb, Shadow, Theme, accent, accent_fill, bar, border, caption,
    card, control, control_hover, danger_hover, error, fill_highlight, glow, hover, info, muted,
    on_accent, palette, panel, resolve, rgb, scoped, selected, status_fill, stripe, strong,
    success, text, warning,
};
use crate::theme::{desktop, tokens};

fn assert_readable(ink: Color32, surface: Color32, mode: Mode) {
    let ratio = rgb(ink).contrast(rgb(surface));
    assert!(
        ratio >= mode.text_minimum(),
        "{mode:?} {ink:?} on {surface:?}: {ratio}"
    );
}

fn check_status(mode: Mode) {
    for (ink, tint) in [
        (warning(), desktop::ALERT_WARNING_FILL),
        (error(), desktop::ALERT_DANGER_FILL),
        (success(), desktop::CHIP_SUCCESS_FILL),
        (info(), desktop::CHIP_INFO_FILL),
    ] {
        let surface = status_fill(tint, ink);
        assert_readable(ink, surface, mode);
        assert_readable(text(), surface, mode);
    }
}

#[test]
fn brand_contrast_survives_custom_surfaces() {
    for mode in Mode::ALL {
        scoped(Palette::brand(mode), true, Density::Comfortable, || {
            check_status(mode);
            assert_readable(strong(), control_hover(), mode);
            for surface in [
                bar(),
                card(),
                stripe(),
                hover(),
                selected(),
                control(),
                panel(),
            ] {
                for label in [text(), muted(), accent()] {
                    assert_readable(label, surface, mode);
                }
                assert!(rgb(border()).contrast(rgb(surface)) >= 3.0);
            }
            assert_readable(on_accent(), accent_fill(), mode);
            let (background, label) = caption();
            assert_readable(label, background, mode);
        });
    }
}

#[test]
fn custom_paint_preserves_contrast_and_restores_the_parent_palette() {
    let parent = palette();
    let custom = [Rgb::BLACK, Rgb::WHITE, Rgb::new(120, 110, 125)];
    for mode in Mode::ALL {
        for theme in Theme::BUILT_INS
            .into_iter()
            .chain(custom.map(Theme::Custom))
        {
            let resolved = resolve(mode, theme);
            assert_eq!(resolved.validate(), Ok(()), "{theme:?} {mode:?}");
            scoped(resolved, false, Density::Comfortable, || {
                check_status(mode);
                assert_readable(strong(), control_hover(), mode);
                for surface in [
                    bar(),
                    card(),
                    stripe(),
                    hover(),
                    selected(),
                    control(),
                    panel(),
                ] {
                    assert_readable(accent(), surface, mode);
                    assert_readable(muted(), surface, mode);
                    assert_readable(strong(), surface, mode);
                    assert!(
                        rgb(border()).contrast(rgb(surface)) >= 3.0,
                        "boundary {mode:?}"
                    );
                }
                assert_readable(on_accent(), accent_fill(), mode);
                assert_readable(on_accent(), fill_highlight(0.25), mode);
                assert_readable(Color32::WHITE, danger_hover(), mode);
                if mode.is_contrast() {
                    assert_eq!(glow(tokens::GLOW_PRIMARY), Shadow::NONE, "contrast");
                }
                scoped(parent, true, Density::Comfortable, || {
                    assert_eq!(palette(), parent, "nested window");
                });
                assert_eq!(palette(), resolved, "outer window");
            });
            assert_eq!(palette(), parent, "paint pass ends");
        }
    }
}
