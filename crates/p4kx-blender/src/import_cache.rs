// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

pub(crate) mod atlas;
pub(crate) mod collision;
mod recipe;
mod sample;

use std::collections::BTreeMap;
use std::io::{self, Write};

use p4kx_gltf::SlotSamples;
use schemars::JsonSchema;
use serde::Serialize;

use self::recipe::{Materials, Paint};
use self::sample::{Image, Images};
use crate::meshes::WrittenMesh;
use crate::png_samples::Facts;
use crate::textures::{Outcome, id_of};
use crate::{Manifest, Mesh, PackageError, PackageResult};

#[derive(Serialize, JsonSchema)]
struct TextureFacts {
    sha256: String,
    #[serde(flatten)]
    facts: Facts,
}

#[derive(Serialize, JsonSchema)]
struct Swatch {
    index: usize,
    primitives: usize,
    factor: [f32; 4],
    material: String,
    paint: Option<Paint>,
    rgba: [f64; 4],
}

#[derive(Serialize, JsonSchema)]
struct MeshColours {
    sha256: String,
    slots: Vec<Swatch>,
}

#[derive(Serialize, JsonSchema)]
pub(crate) struct Cache {
    schema: u8,
    textures: BTreeMap<String, TextureFacts>,
    meshes: BTreeMap<String, MeshColours>,
    #[serde(skip_serializing_if = "Option::is_none")]
    collision: Option<collision::Collision>,
}

#[derive(Default)]
struct ByteCount(u64);

impl Write for ByteCount {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 = self.0.saturating_add(bytes.len() as u64);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn store(manifest: &mut Manifest, cache: Cache) -> Result<(), serde_json::Error> {
    // The portable reader counts the trailing newline in its manifest limit.
    const LIMIT: u64 = 64 * 1024 * 1024;
    manifest.import_cache = Some(serde_json::to_value(cache)?);
    let mut size = ByteCount::default();
    serde_json::to_writer(&mut size, &manifest)?;
    if size.0 < LIMIT {
        crate::manifest::IMPORT_CACHE_VERSION.clone_into(&mut manifest.version);
    } else {
        manifest.import_cache = None;
    }
    Ok(())
}

fn swatch(
    mesh: &Mesh,
    slot: &SlotSamples,
    materials: &Materials<'_>,
    images: &Images<'_>,
) -> Option<Swatch> {
    let binding = mesh.materials.get(slot.index)?;
    if binding.index != slot.index || binding.archive_default {
        return None;
    }
    let id = binding.material.as_ref()?;
    let desc = materials.descriptions.get(id.as_str())?;
    let (paint, rgba) = if desc.shader.to_ascii_lowercase().contains("glass") {
        let mut rgba = slot.glass?;
        for (c, factor) in rgba.iter_mut().zip(slot.factor) {
            *c = (*c * f64::from(factor)).clamp(0.0, 1.0);
        }
        (None, rgba)
    } else {
        let paint = materials.paint(desc, mesh.palette_id.as_deref())?;
        let [red, green, blue] = paint.average(&slot.faces, images)?;
        (Some(paint), [red, green, blue, 1.0])
    };
    Some(Swatch {
        index: slot.index,
        primitives: slot.primitives,
        factor: slot.factor,
        material: id.clone(),
        paint,
        rgba,
    })
}

fn colours(
    manifest: &Manifest,
    written: &[WrittenMesh],
    images: &Images<'_>,
) -> BTreeMap<String, MeshColours> {
    let materials = Materials::new(&manifest.materials, &manifest.palettes);
    manifest
        .meshes
        .iter()
        .zip(written)
        .filter_map(|(mesh, glb)| {
            if mesh.file != glb.file.path || mesh.rig.is_some() {
                return None;
            }
            let slots: Vec<_> = glb
                .summary
                .viewport_samples
                .iter()
                .filter_map(|slot| swatch(mesh, slot, &materials, images))
                .collect();
            (!slots.is_empty()).then(|| {
                (
                    mesh.id.clone(),
                    MeshColours {
                        sha256: glb.file.sha256.clone(),
                        slots,
                    },
                )
            })
        })
        .collect()
}

pub(crate) fn attach(
    manifest: &mut Manifest,
    outcomes: &[Outcome],
    written: &[WrittenMesh],
    collision: Option<collision::Collision>,
) -> PackageResult<()> {
    let mut textures = BTreeMap::new();
    let mut images = Images::new();
    for (i, outcome) in outcomes.iter().enumerate() {
        if let Outcome::Written {
            png: Some(png),
            artifact,
            encoding,
            ..
        } = outcome
        {
            textures.insert(
                id_of(i),
                TextureFacts {
                    sha256: artifact.sha256().to_owned(),
                    facts: png.facts,
                },
            );
            if let Some(pixels) = &png.pixels {
                images.insert(
                    id_of(i),
                    Image {
                        pixels,
                        encoding: *encoding,
                    },
                );
            }
        }
    }
    let meshes = colours(manifest, written, &images);
    if !textures.is_empty() || !meshes.is_empty() || collision.is_some() {
        let cache = Cache {
            schema: 1,
            textures,
            meshes,
            collision,
        };
        store(manifest, cache).map_err(|error| {
            PackageError::write(std::path::Path::new(crate::MANIFEST_FILE), error.into())
        })?;
    }
    Ok(())
}
