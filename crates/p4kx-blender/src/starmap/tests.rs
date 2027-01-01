// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::Cursor;
use std::sync::atomic::AtomicBool;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

use super::{raster, sources};
use crate::PackageWriteContext;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn globe_wraps_from_negative_x_and_starts_at_the_north_pole() -> TestResult {
    let source = raster::Grid::new(4, 2, vec![0, 1, 2, 3, 4, 5, 6, 7])?;
    let samples: Vec<_> = (0..2)
        .flat_map(|y| (0..4).map(move |x| (x, y)))
        .map(|(x, y)| source.sample(x, y, 4, 2))
        .collect();
    assert_eq!(
        samples,
        [2, 3, 0, 1, 6, 7, 4, 5],
        "longitude shift must preserve latitude"
    );
    Ok(())
}

#[test]
fn authored_map_wraps_a_quarter_turn_without_flipping_latitude() -> TestResult {
    let source = raster::Grid::new(4, 2, (0..8).map(|v| [v, v, v, 255]).collect())?;
    let pixels: Vec<_> = (0..2)
        .flat_map(|y| (0..4).map(move |x| (x, y)))
        .map(|(x, y)| source.starmap_rgb(x, y)[0])
        .collect();
    assert_eq!(
        pixels,
        [1, 2, 3, 0, 5, 6, 7, 4],
        "material seam and orientation"
    );
    Ok(())
}

#[test]
fn invalid_map_lengths_are_rejected() {
    assert!(raster::Grid::new(2, 2, vec![0; 3]).is_err(), "short map");
    assert!(raster::Grid::<u8>::new(0, 0, vec![]).is_err(), "empty map");
}

#[test]
fn terrain_uses_the_source_sample_at_the_shifted_pixel_centre() -> TestResult {
    let grid = raster::Grid::new(4, 2, vec![0_u16, 2, 4, 6, 8, 10, 12, 14])?;
    assert_eq!(grid.sample(0, 0, 2, 1), 14, "eastern half");
    assert_eq!(grid.sample(1, 0, 2, 1), 10, "western half");
    Ok(())
}

#[test]
fn material_requires_a_unique_texture_binding() -> TestResult {
    let source=br#"<Material><Textures><Texture Map="TexSlot1" File="noise.tif"/><Texture Map="TexSlot4" File="planet.tif"/></Textures></Material>"#;
    assert_eq!(
        super::planet::texture_slot("test.mtl", source, "TexSlot4")?,
        "planet.tif",
        "body colour slot"
    );
    assert!(
        super::planet::texture_slot("test.mtl", source, "TexSlot8").is_err(),
        "no relief binding"
    );
    let duplicate=br#"<Material><Textures><Texture Map="TexSlot4" File="a.tif"/><Texture Map="TexSlot4" File="b.tif"/></Textures></Material>"#;
    assert!(
        super::planet::texture_slot("test.mtl", duplicate, "TexSlot4").is_err(),
        "ambiguous binding"
    );
    Ok(())
}

#[test]
fn atmospheric_inputs_keep_units_and_optional_cloud_layer() -> TestResult {
    let source = serde_json::json!({
        "General":{"AtmoHeight": 20.0},
        "Rayleigh":{"HeightScale":3.0,"Beta":[0.001,0.002,0.003]},
        "Mie":{"HeightScale":1.0,"Beta":[0.01,0.01,0.01],"G":0.75},
        "Shading":{"InscatterTint":[1.0,0.8,0.9]},
        "Absorption":{"LayerHeight":2.0,"LayerThickness":3.0,"Beta":[0.0,0.0,0.0]}
    });
    let mut profile: super::atmosphere::Atmosphere = serde_json::from_value(source)?;
    let dry = serde_json::to_value(&profile)?;
    assert!(dry.get("cloudLayer").is_none(), "no implied cloud layer");
    profile.cloud_layer = Some(serde_json::from_value(serde_json::json!({
        "Enabled":true, "MinCloudHeight":0.5, "MaxCloudHeight":5.0
    }))?);
    let value = serde_json::to_value(profile)?;
    assert_eq!(
        value.pointer("/geometry/heightKm"),
        Some(&serde_json::json!(20.0)),
        "source height"
    );
    assert_eq!(
        value.pointer("/mie/anisotropy"),
        Some(&serde_json::json!(0.75)),
        "phase parameter"
    );
    assert_eq!(
        value.pointer("/cloudLayer/baseKm"),
        Some(&serde_json::json!(0.5)),
        "cloud base"
    );
    assert_eq!(
        value.pointer("/rayleigh/betaPerKm/2"),
        Some(&serde_json::json!(0.003)),
        "blue scattering"
    );
    Ok(())
}

#[test]
fn nested_body_inherits_rotation_through_unmarked_frames() -> TestResult {
    let xml=br#"<ObjectContainer><ChildObjectContainers>
    <Child rot="1,0,0,1"><ChildObjectContainers>
      <Child name="Data\moon.socpak" rot="1,1,0,0" starMapRecord="00000000-0000-0000-0000-000000000001"/>
    </ChildObjectContainers></Child>
    </ChildObjectContainers></ObjectContainer>"#;
    let bodies = sources::placements(xml, "test", |_| {
        Ok(Some(sources::Binding {
            kind: sources::Kind::Moon,
            material: String::from("moon.mtl"),
        }))
    })?;
    let [moon] = bodies.as_slice() else {
        return Err("expected one moon".into());
    };
    assert_eq!(moon.container, "Data/moon.socpak", "normalised path");
    assert!(
        moon.rotation_wxyz
            .into_iter()
            .all(|v| (v - 0.5).abs() < 1e-12),
        "parent precedes local rotation"
    );
    Ok(())
}

#[test]
fn invalid_frames_fail_before_rendering() {
    let xml=br#"<ObjectContainer><ChildObjectContainers><Child rot="0,0,0,0"/></ChildObjectContainers></ObjectContainer>"#;
    assert!(
        matches!(
            sources::placements(xml, "test", |_| Ok(None)),
            Err(super::SurfaceError::Invalid("invalid rotation"))
        ),
        "zero quaternion"
    );
}

#[test]
fn height_samples_keep_both_bytes_in_network_order() -> TestResult {
    let cancelled = AtomicBool::new(false);
    let context = PackageWriteContext::standalone(&|| false, &cancelled);
    let encoded = raster::png(&context, |_, _| 0x1234_u16.to_be_bytes())?;
    let mut reader = png::Decoder::new(Cursor::new(STANDARD.decode(encoded)?)).read_info()?;
    let mut samples = vec![0; reader.output_buffer_size().ok_or("unbounded output")?];
    let info = reader.next_frame(&mut samples)?;
    assert_eq!(
        (info.width, info.height),
        (raster::WIDTH, raster::HEIGHT),
        "globe size"
    );
    assert_eq!(info.bit_depth, png::BitDepth::Sixteen, "height precision");
    assert_eq!(info.color_type, png::ColorType::Grayscale, "one channel");
    assert!(
        samples
            .as_chunks::<2>()
            .0
            .iter()
            .all(|p| *p == [0x12, 0x34]),
        "height byte order"
    );
    Ok(())
}

#[test]
fn cancelled_projection_produces_no_image() {
    let cancelled = AtomicBool::new(false);
    let context = PackageWriteContext::standalone(&|| true, &cancelled);
    assert!(
        raster::png(&context, |_, _| [0]).is_err(),
        "cancel before first row"
    );
}
