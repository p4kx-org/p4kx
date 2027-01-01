// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Project the system's placed nebula brushes to an equirectangular environment.

mod mesh;
pub(crate) mod system;
mod texture;

use std::io;
use std::path::Path;

use p4kx_extraction::OriginDigestWriter;
use p4kx_texture::{HdrImage, write_exr};
use rayon::prelude::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use sky_sampling::{MeshSampler, Vec3, equirect_direction};

use crate::package_receipt::PackageFile;
use crate::{Manifest, PackageError, PackageResult, PackageWriteContext};

const WIDTH: u32 = 4096;
const HEIGHT: u32 = WIDTH / 2;
pub(crate) const FILE: &str = "system-sky.exr";

/// Authored system sky in Blender's environment orientation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SystemSky {
    /// Star system selected from the source archive.
    pub system: String,
    /// System star colour in eight-bit sRGB.
    pub star_srgb: [u8; 3],
    /// Receipt-bound high dynamic range environment.
    pub file: String,
}

pub(crate) fn extras(
    manifest: &mut Manifest,
    staging: &Path,
    context: &PackageWriteContext<'_>,
) -> PackageResult<Vec<PackageFile>> {
    let mut files = Vec::new();
    files.extend(crate::shader_graphs::write(manifest, staging, context)?);
    let Some((archive, system)) = context.sky else {
        return Ok(files);
    };
    let path = staging.join(FILE);
    let error = |why: String| PackageError::write(&path, io::Error::other(why));
    context.check()?;
    let (sampler, faces) = mesh::load(archive, system).map_err(error)?;
    let star_srgb = system::star(archive, system, context).map_err(error)?;
    let pixels = bake(&sampler, &faces, context)?;
    let image = sky_image(pixels).map_err(error)?;
    context.check()?;
    let (mut output, ownership) = context.create_file(&path)?.into_parts();
    let mut writer = OriginDigestWriter::new(&mut output);
    write_exr(&image, &mut writer).map_err(|e| error(e.to_string()))?;
    let digest = writer.finish().map_err(|e| PackageError::write(&path, e))?;
    ownership.ensure_writable(&path, context.cancel_flag())?;
    output
        .sync_all()
        .map_err(|e| PackageError::write(&path, e))?;
    files.push(PackageFile::new(FILE.to_owned(), &digest));
    manifest.system_sky = Some(SystemSky {
        star_srgb,
        file: FILE.into(),
        system: system.into(),
    });
    Ok(files)
}

fn bake(
    sampler: &MeshSampler,
    faces: &texture::Faces,
    context: &PackageWriteContext<'_>,
) -> PackageResult<Vec<[f32; 3]>> {
    let mut pixels = vec![[0.0; 3]; (WIDTH * HEIGHT) as usize];
    pixels
        .par_chunks_mut(WIDTH as usize)
        .enumerate()
        .try_for_each(|(row, line)| {
            context.check()?;
            for (x, pixel) in (0..WIDTH).zip(line) {
                let ray =
                    equirect_direction(x, u32::try_from(row).unwrap_or_default(), WIDTH, HEIGHT);
                *pixel = sampler
                    .front_hits(ray)
                    .into_iter()
                    .fold(Vec3::ZERO, |behind, hit| faces.blend(behind, hit))
                    .to_array();
            }
            Ok::<(), PackageError>(())
        })?;
    Ok(pixels)
}

fn sky_image(pixels: Vec<[f32; 3]>) -> Result<HdrImage, String> {
    let channels = pixels.into_flattened();
    if channels.iter().any(|v| !v.is_finite()) || !channels.iter().any(|&v| v > 0.0) {
        return Err("system sky has no valid radiance".into());
    }
    HdrImage::new(WIDTH, HEIGHT, channels).map_err(|e| e.to_string())
}
