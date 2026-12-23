// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{BLUE, GREEN, codes, field, plain, render};
use crate::support::{CLEAR, assert_pixel};

#[test]
fn html_text_takes_colour_and_size_from_its_markup() {
    let markup = plain("<p><font color=\"#0000FF\">A</font>&#67;</p>").html();
    let raster = render(&field(&markup));
    assert_pixel(&raster.image, (6, 36), BLUE, 0);
    assert_pixel(&raster.image, (18, 36), GREEN, 0);
    let small = plain("<font size=\"10\">A</font>").html();
    let raster = render(&field(&small));
    assert_pixel(&raster.image, (4, 37), GREEN, 0);
    assert_pixel(&raster.image, (6, 33), CLEAR, 0);
}

#[test]
fn nested_fonts_restore_the_outer_style_after_the_attribute_limit() {
    let outer = format!(
        "<font face='Missing Face' {} color='#0000ff' color='#ff0000'>A<font color='#00ff00'>&#67;</font>AB</font>",
        "x='y' ".repeat(14)
    );
    let flat = "<font face='Missing Face' color='#0000ff'>A</font><font face='Missing Face' color='#00ff00'>C</font><font face='Missing Face' color='#0000ff'>AB</font>";
    let nested = render(&field(&plain(&outer).html()));
    let reference = render(&field(&plain(flat).html()));
    assert_eq!(nested.image.pixels(), reference.image.pixels());
    assert_eq!(codes(&nested), codes(&reference));
    assert_pixel(&nested.image, (6, 36), BLUE, 0);
    assert_pixel(&nested.image, (18, 36), GREEN, 0);
    assert_pixel(&nested.image, (30, 36), BLUE, 0);
}
