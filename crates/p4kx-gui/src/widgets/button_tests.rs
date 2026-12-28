// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::button::{Kind, Phase, look};
use crate::theme::desktop::GHOST_HOVER;
use crate::theme::ink;
use crate::theme::tokens::{GLOW_PRIMARY, GLOW_PRIMARY_LG};

#[test]
fn the_cta_is_filled_orange_with_black_text_and_a_bloom() {
    let rest = look(Kind::Cta, Phase::Rest);
    let hover = look(Kind::Cta, Phase::Hover);

    assert_eq!(rest.fill, ink::accent_fill(), "fill");
    assert_eq!(rest.text, ink::on_accent(), "text");
    assert_eq!(rest.glow, Some(ink::glow(GLOW_PRIMARY)), "bloom");
    assert_eq!(hover.fill, ink::fill_highlight(0.25), "hover fill");
    assert_eq!(hover.glow, Some(ink::glow(GLOW_PRIMARY_LG)), "hover bloom");
    assert_eq!(
        look(Kind::Cta, Phase::Pressed).fill,
        ink::fill_highlight(0.1),
        "pressed"
    );
}

#[test]
fn a_ghost_has_a_control_fill_and_a_grey_border_that_turn_orange_on_hover() {
    let rest = look(Kind::Ghost, Phase::Rest);
    let hover = look(Kind::Ghost, Phase::Hover);

    assert_eq!(rest.fill, ink::control(), "fill");
    assert_eq!(rest.border, ink::border(), "border");
    assert_eq!(rest.text, ink::text(), "text");
    assert_eq!(hover.fill.a(), 0, "hover replaces the fill");
    assert_eq!(
        hover.tint,
        ink::tint(GHOST_HOVER, ink::accent()),
        "hover tint"
    );
    assert_eq!(hover.border, ink::accent(), "hover border");
    assert_eq!(hover.text, ink::accent_hover(), "hover text");
}

#[test]
fn an_outline_is_unfilled_and_orange() {
    let rest = look(Kind::Outline, Phase::Rest);

    assert_eq!(rest.fill.a(), 0, "no fill");
    assert_eq!(rest.border, ink::accent(), "border");
    assert_eq!(rest.text, ink::accent(), "text");
}
