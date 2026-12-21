// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::*;

const LIGHT_MAP: [u8; 4] = [210, 210, 210, OPAQUE];
const DARK_DIFFUSE: [u8; 4] = [20, 20, 20, OPAQUE];

fn pixel(texel: [u8; 4]) -> RgbaImage {
    RgbaImage::new(1, 1, texel.to_vec()).expect("a one-texel image")
}

#[test]
fn a_coloured_iris_replaces_the_source_hue_and_keeps_detail() {
    let brown = [1.0, 0.2, 0.05];
    let blue = [0.0, 0.0, 1.0];
    assert_eq!(iris_colour(brown, blue, 1.0), [0, 0, 255]);
    assert_eq!(iris_colour([0.0; 3], blue, 1.0), [0; 3]);
    assert_eq!(
        iris_colour(brown, [1.0; 3], 1.0),
        iris_colour(brown, blue, 0.0)
    );
}

#[test]
fn eye_alpha_masks_linear_iris_tint_without_making_the_sclera_transparent() {
    let tint = Tints {
        diffuse: [1.0, 0.0, 0.0],
        specular: [0.0; 3],
        decal: None,
    };
    let eye = |alpha, has_alpha| {
        let texture = LoadedTexture::new(pixel([255, 255, 255, alpha]), has_alpha);
        let image = base_colour(&texture, None, tint, BaseAlpha::Iris, None).expect("an eye");
        texel(&image, 0, 0)
    };
    assert_eq!(eye(0, true), [255; 4]);
    assert_eq!(eye(255, false), [255; 4]);
    assert_eq!(eye(255, true), [255, 0, 0, 255]);
    assert_eq!(eye(128, true), [255, 187, 187, 255]);
}

fn base(specular: [f32; 3]) -> [u8; 3] {
    let tints = Tints {
        diffuse: [1.0; 3],
        specular,
        decal: None,
    };
    let diffuse = LoadedTexture::new(pixel(DARK_DIFFUSE), false);
    let specular = LoadedTexture::new(pixel(LIGHT_MAP), false);
    let image = base_colour(&diffuse, Some(&specular), tints, BaseAlpha::Opaque, None)
        .expect("a base colour image");
    let [red, green, blue, _] = texel(&image, 0, 0);
    [red, green, blue]
}

const DECALS: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn painted(masks: [u8; 3]) -> [u8; 4] {
    let [red, green, blue] = masks;
    let image = opacity_colour(
        &pixel([red, green, blue, OPAQUE]),
        Coverage::Stencil(DECALS),
    )
    .expect("a base colour image");
    texel(&image, 0, 0)
}

#[test]
fn without_decal_colours_an_opacity_map_gives_white_with_its_red_as_alpha() {
    let image = opacity_colour(&pixel([64, 200, 180, OPAQUE]), Coverage::Red).expect("an image");
    assert_eq!(texel(&image, 0, 0), [OPAQUE, OPAQUE, OPAQUE, 64]);
}

#[test]
fn each_mask_of_a_stencil_map_takes_its_decal_colour() {
    assert_eq!(painted([OPAQUE, 0, 0]), [OPAQUE, 0, 0, OPAQUE]);
    assert_eq!(painted([0, OPAQUE, 0]), [0, OPAQUE, 0, OPAQUE]);
    assert_eq!(painted([0, 0, OPAQUE]), [0, 0, OPAQUE, OPAQUE]);
}

#[test]
fn a_texel_that_one_mask_covers_partly_takes_only_the_colour_of_that_mask() {
    assert_eq!(painted([0, 128, 0]), [0, OPAQUE, 0, 128]);
    assert_eq!(painted([0, 0, 64]), [0, 0, OPAQUE, 64]);
    assert_eq!(painted([0, 0, 0])[3], 0, "no mask, no alpha");
}

#[test]
fn the_alpha_of_a_decal_is_its_strongest_mask_and_the_later_mask_covers_the_earlier() {
    let [red, green, blue, alpha] = painted([OPAQUE, OPAQUE, 128]);
    assert_eq!(alpha, OPAQUE);
    assert_eq!(red, 0, "green covers red");
    assert!(green > 0 && blue > 0, "blue is blended over green");
    assert_eq!(painted([40, 0, 0])[3], 40);
}

#[test]
fn red_precedes_blue_where_the_green_mask_is_clear() {
    assert_eq!(painted([OPAQUE, 0, OPAQUE]), [OPAQUE, 0, 0, OPAQUE]);
    let [red, green, blue, alpha] = painted([128, 0, OPAQUE]);
    assert_eq!(green, 0);
    assert_eq!(alpha, OPAQUE);
    assert!(red.abs_diff(188) <= 1 && blue.abs_diff(187) <= 1);
    assert_eq!(painted([OPAQUE, 1, OPAQUE]), [0, 0, OPAQUE, OPAQUE]);
}

#[test]
fn a_dark_specular_colour_darkens_a_light_specular_map() {
    let [red, ..] = base([0.061; 3]);
    assert!(red < 80, "the map is multiplied by the dark colour: {red}");
}

#[test]
fn a_bright_specular_colour_keeps_the_light_map_as_the_colour() {
    let [red, ..] = base([1.0; 3]);
    assert!(red.abs_diff(210) <= 1, "the map is the colour: {red}");
}

#[test]
fn a_dark_specular_colour_makes_the_metalness_of_the_map_small() {
    let specular = LoadedTexture::new(pixel(LIGHT_MAP), false);
    let image = metallic_roughness(None, Some(&specular), [0.061; 3], None)
        .expect("a metallic-roughness image")
        .expect("a specular map gives an image")
        .image;
    let [_, _, metallic, _] = texel(&image, 0, 0);
    assert_eq!(metallic, 0);
}

#[test]
fn selected_red_gloss_and_ddna_alpha_remain_independent() {
    let finish = Some(SurfaceFinish::new(0.5, Some(0.8)));
    for alpha in [0, 64, 128, 255] {
        let image = pixel([37, 89, 201, alpha]);
        for (channel, scalar) in [
            (Smoothness::ExplicitRed(&image), 37),
            (Smoothness::NormalAlpha(&image), alpha),
        ] {
            let packed = metallic_roughness(Some(channel), None, [1.0; 3], finish)
                .expect("valid packed image")
                .expect("a scalar source");
            let expected = (f32::from(scalar) / 255.0 * 0.5).mul_add(-0.8, 1.0);
            let green = texel(&packed.image, 0, 0)[1];
            assert!((unit(green) - expected).abs() <= 0.5 / 255.0);
        }
        let legacy =
            metallic_roughness(Some(Smoothness::ExplicitRgb(&image)), None, [1.0; 3], None)
                .expect("valid legacy image")
                .expect("a colour source");
        let luminance = 0.0722_f32.mul_add(201.0, 0.7152_f32.mul_add(89.0, 0.2126 * 37.0));
        let expected = 1.0 - luminance / 255.0;
        assert!((unit(texel(&legacy.image, 0, 0)[1]) - expected).abs() <= 0.5 / 255.0);
    }
}
