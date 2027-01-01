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
fn polar_discs_map_to_separate_halves_at_every_longitude() -> TestResult {
    let discs = raster::Grid::new(4, 2, vec![1, 1, 2, 2, 1, 1, 2, 2])?;
    for x in 0..raster::WIDTH {
        assert_eq!(discs.hemisphere(x, 0), 1, "north pole");
        assert_eq!(discs.hemisphere(x, raster::HEIGHT / 2 - 1), 1, "north rim");
        assert_eq!(discs.hemisphere(x, raster::HEIGHT / 2), 2, "south rim");
        assert_eq!(discs.hemisphere(x, raster::HEIGHT - 1), 2, "south pole");
    }
    Ok(())
}

#[test]
fn invalid_map_lengths_are_rejected() {
    assert!(raster::Grid::new(2, 2, vec![0; 3]).is_err(), "short map");
    assert!(raster::Grid::<u8>::new(0, 0, vec![]).is_err(), "empty map");
}

#[test]
fn sea_boundary_uses_the_exported_normalisation() {
    let mut mapping = super::export::HeightMapping {
        scale_metres: 4000.0,
        zero_level: 0.25,
        sea_level_metres: Some(1000.0),
        frozen: false,
    };
    let water = mapping.sea_colour(32767);
    assert!(water.is_some(), "below sea level");
    assert_eq!(mapping.sea_colour(32768), None, "above sea level");
    mapping.frozen = true;
    assert_ne!(water, mapping.sea_colour(32767), "ice and open water");
    mapping.sea_level_metres = None;
    assert_eq!(mapping.sea_colour(0), None, "dry moon");
}

#[test]
fn nested_body_inherits_rotation_through_unmarked_frames() -> TestResult {
    let xml=br#"<ObjectContainer><ChildObjectContainers>
    <Child rot="1,0,0,1"><ChildObjectContainers>
      <Child name="Data\moon.socpak" rot="1,1,0,0" starMapRecord="00000000-0000-0000-0000-000000000001"/>
    </ChildObjectContainers></Child>
    </ChildObjectContainers></ObjectContainer>"#;
    let bodies = sources::placements(xml, "test", |_| Ok(Some(sources::Kind::Moon)))?;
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
