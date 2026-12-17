// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fmt::Write as _;

use super::{LayerMaps, LayerPlan, Layered};

impl LayerPlan {
    fn append_specular_fingerprint(&self, key: &mut String) {
        if let Some((source, repeats)) = &self.specular_map {
            let _ = write!(
                key,
                "|specular={}:{:x?}:{:x?}",
                source.identity(),
                repeats.map(f32::to_bits),
                self.specular.map(f32::to_bits),
            );
        }
    }
}

impl Layered {
    pub(crate) fn finish_fingerprint(&self) -> String {
        let mut text = self.fingerprint(true);
        let has_specular = self.has_specular_map();
        for layer in &self.layers {
            let _ = write!(
                text,
                "|finish={:?}:{:x}",
                layer.finish,
                layer.roughness.to_bits()
            );
            if has_specular {
                layer.append_specular_fingerprint(&mut text);
                let _ = write!(text, "|metal={:x}", layer.metal.to_bits());
                if layer.specular_map.is_some() && layer.forces_metallic_reflectance() {
                    text.push_str("|full-metal");
                }
            }
            for (source, tiling) in &layer.gloss {
                let _ = write!(
                    text,
                    "|gloss={}:{:x}:{:x}",
                    source.identity(),
                    tiling[0].to_bits(),
                    tiling[1].to_bits()
                );
            }
        }
        if has_specular {
            self.append_decode_dependencies(&mut text);
        }
        text
    }

    /// Returns the image cache key for the diffuse or normal map blend.
    pub(crate) fn fingerprint(&self, normal: bool) -> String {
        let mut text = String::new();
        if !normal && let Some((source, repeats)) = &self.macro_ao {
            let _ = write!(
                text,
                "ao={}:{:x?}|",
                source.identity(),
                repeats.map(f32::to_bits)
            );
        }
        if let Some(mask) = &self.mask {
            let _ = write!(text, "mask={}", mask.identity());
        }
        for layer in &self.layers {
            let map = if normal {
                &layer.normal
            } else {
                &layer.diffuse
            };
            let (path, tiling) = map
                .as_ref()
                .map_or((String::new(), [0.0; 2]), |(source, tiling)| {
                    (source.identity(), *tiling)
                });
            let _ = write!(
                text,
                "|{}:{}:{:x}:{:x}:{:x}",
                layer.at,
                path,
                tiling[0].to_bits(),
                tiling[1].to_bits(),
                layer.share.to_bits(),
            );
            if !normal {
                let _ = write!(
                    text,
                    ":{:x?}:{:x?}:{:x}",
                    layer.colour.map(f32::to_bits),
                    layer.specular.map(f32::to_bits),
                    layer.metal.to_bits(),
                );
                if layer.cutout {
                    text.push_str("|cutout");
                }
                if layer.diffuse_if_unreflected {
                    text.push_str("|unreflected-diffuse");
                }
                layer.append_specular_fingerprint(&mut text);
            }
        }
        if !normal && self.has_specular_map() {
            self.append_decode_dependencies(&mut text);
        }
        text
    }

    fn append_decode_dependencies(&self, key: &mut String) {
        append_exact_paths(
            key,
            "decode-diffuse",
            self.required_paths(LayerMaps::Diffuse),
        );
        append_exact_paths(key, "decode-finish", self.required_paths(LayerMaps::Finish));
        append_exact_paths(
            key,
            "decode-specular",
            self.specular_sources().map(|source| source.path.as_str()),
        );
    }
}

fn append_exact_paths<'path>(
    key: &mut String,
    label: &str,
    paths: impl Iterator<Item = &'path str>,
) {
    for path in paths {
        let _ = write!(key, "|{label}={}:{}", path.len(), path);
    }
}
