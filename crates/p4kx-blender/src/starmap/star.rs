// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::f64::consts::{PI, TAU};

use p4kx_extraction::Archive;

use super::export::{Appearance, Method, SurfaceError};
use super::raster::{self, HEIGHT, WIDTH};
use super::sources::Body;
use crate::PackageWriteContext;
use crate::sky::system;

pub(super) fn render(
    archive: &Archive,
    body: &Body,
    context: &PackageWriteContext<'_>,
) -> Result<Appearance, SurfaceError> {
    let light = system::star(archive, &body.system, context).map_err(SurfaceError::Detail)?;
    let phase = TAU * f64::from(crc32c::crc32c(body.guid.as_bytes())) / f64::from(u32::MAX);
    let colour_png = raster::png(context, |x, y| {
        let lat = PI * (0.5 - (f64::from(y) + 0.5) / f64::from(HEIGHT));
        let lon = TAU * ((f64::from(x) + 0.5) / f64::from(WIDTH) - 0.5);
        let (a, b, c) = (lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin());
        let variation = [9.0, 27.0, 83.0, 197.0]
            .into_iter()
            .map(|scale| {
                let wobble =
                    (a + c).mul_add(scale, phase).sin() + (b - a).mul_add(scale, -phase).cos();
                (b.mul_add(scale, wobble * 2.0)).sin() * (c.mul_add(scale, wobble)).cos()
            })
            .sum::<f64>();
        light.map(|value| raster::byte(f64::from(value) * variation.mul_add(0.085, 0.87)))
    })?;
    Ok(Appearance {
        method: Method::StellarGranulation,
        colour_png,
        native_colour_png: None,
        atmosphere: None,
        gas_giant: None,
        height_png: None,
        height_mapping: None,
        clouds_png: None,
        radius_metres: None,
        sources: vec![body.container.clone()],
    })
}
