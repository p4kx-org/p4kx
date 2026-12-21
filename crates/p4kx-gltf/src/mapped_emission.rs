// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use gltf_json as json;
use json::extensions::texture::{TextureTransform, TextureTransformOffset, TextureTransformScale};
use p4kx_model::Material;

use crate::texture_cache::Decoded;
use crate::texture_loader::LoadedTexture;
use crate::texture_pixels::{OPAQUE, RGBA, Tints, colour_decoder, encode, fill, texel};
use crate::texture_plan::{Failure, Job, Key};
use crate::texture_report::TextureRole;
use crate::texture_roles::{Source, canonical};

fn active_map(material: &Material) -> Option<&str> {
    let slot = material
        .display_emission_map()
        .or_else(|| material.macro_emission_map())?;
    let file = slot.file.trim();
    (!file.starts_with('$')
        && material.glow > 0.0
        && material.emissive.iter().any(|&value| value > 0.0))
    .then_some(file)
}

pub(crate) fn preview_key(material: &Material) -> Option<String> {
    let background = material.display_background()?;
    let file = canonical(active_map(material)?)?;
    Some(format!(
        "display:{background:?}:{:?}:{}:{file}",
        material.emissive, material.glow
    ))
}

pub(crate) fn preview_job(material: &Material, tints: Tints) -> Option<Job> {
    material.display_background()?;
    job(material, tints, &mut Vec::new())
}

pub(crate) fn job(material: &Material, tints: Tints, refused: &mut Vec<Failure>) -> Option<Job> {
    let file = active_map(material)?;
    let Some(path) = canonical(file) else {
        refused.push(Failure {
            role: TextureRole::Emissive,
            file: file.to_owned(),
            reason: crate::texture_roles::REFUSED.to_owned(),
        });
        return None;
    };
    let source = Source {
        path,
        file: file.to_owned(),
        gloss: false,
        opacity: false,
    };
    Some(Job {
        key: Key::Emissive {
            source: source.identity(),
        },
        diffuse: Some(source),
        normal: None,
        specular: None,
        explicit_gloss: Vec::new(),
        tints,
        layered: None,
    })
}

pub(crate) fn texture_info(
    material: &Material,
    index: json::Index<json::Texture>,
) -> json::texture::Info {
    let mut info = crate::materials::texture_info(index);
    if let Some(slot) = material.macro_emission_map() {
        let scale = crate::layer_plan::emission_scale(material, slot);
        let offset = crate::layer_plan::emission_offset(slot);
        if scale
            .into_iter()
            .any(|axis| axis.to_bits() != 1.0_f32.to_bits())
            || offset.into_iter().any(|axis| axis != 0.0)
        {
            info.extensions.get_or_insert_default().texture_transform = Some(TextureTransform {
                tex_coord: Some(info.tex_coord),
                scale: TextureTransformScale(scale),
                offset: TextureTransformOffset(offset),
                ..TextureTransform::default()
            });
        }
    }
    info
}

/// Composites the lit motif over its background in linear colour for the single-map viewer.
pub(crate) fn preview(material: &Material, job: &Job, decoded: &Decoded) -> Option<LoadedTexture> {
    let source = job.diffuse.as_ref()?;
    let texture = decoded.get(&source.path)?.as_ref().ok()?;
    let image = &texture.image;
    let [red, green, blue] = material.display_background()?;
    let [r, g, b] = material
        .emissive
        .map(|value| value.max(0.0) * material.glow);
    let decode = colour_decoder(texture.decoded_transfer());
    let width = image.width();
    let result = fill(width, image.height(), |y, out| {
        for (x, pixel) in out.as_chunks_mut::<RGBA>().0.iter_mut().enumerate() {
            let [sr, sg, sb, _] =
                texture.straight_texel(texel(image, x, y), y * width as usize + x);
            *pixel = [
                encode(decode(sr).mul_add(r, red)),
                encode(decode(sg).mul_add(g, green)),
                encode(decode(sb).mul_add(b, blue)),
                OPAQUE,
            ];
        }
    })
    .ok()?;
    Some(LoadedTexture::new(result, false))
}
