// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_gltf::{LoadedTexture, TextureLoadError, TextureLoader};
use p4kx_texture::{DdsPngEncoding, DdsTransfer, DxgiFormat, TextureFormat};
use sha2::{Digest as _, Sha256};

use crate::archive_material_reference::asset_path as archive_path;
use crate::path_index::PathIndex;
use crate::texture_preview::ObservedPreviewImage;
use crate::{ConversionError, DdsSourceInfo, Texture};

#[path = "model_ddna_dds.rs"]
mod ddna_dds;
#[path = "model_texture_dds.rs"]
mod dds;
#[cfg(test)]
#[path = "model_texture_directory_tests.rs"]
mod directory_tests;
#[path = "model_texture_mip.rs"]
mod mip_selection;
#[path = "model_texture_origins.rs"]
mod origin;

pub use ddna_dds::{DdnaMipReason, ObservedDdnaDds};
pub use dds::{ModelDdsRefusal, ObservedModelDds};
pub use origin::{ArchiveTextureReads, TextureTransferUses};

/// The most pixels one texture of a model may hold: 8192 × 8192.
pub const MAX_MODEL_TEXTURE_PIXELS: u64 = 1 << 26;

const DXGI_WITH_ALPHA: &[u32] = &[
    1, 2, 3, 4, 9, 10, 11, 12, 13, 14, 23, 24, 25, 27, 28, 29, 30, 31, 32, 65, 73, 74, 75, 76, 77,
    78, 86, 87, 90, 91, 97, 98, 99, 115,
];

/// Loads the textures of a model's materials from the Entries of an Archive.
pub struct ArchiveTextures<'i, 'a> {
    index: &'i PathIndex<'a>,
}

impl<'i, 'a> ArchiveTextures<'i, 'a> {
    /// Loads textures from the Entries `index` is over.
    #[must_use]
    pub const fn new(index: &'i PathIndex<'a>) -> Self {
        Self { index }
    }
}

/// One decoded model image with its actual DDS metadata and source inputs.
#[derive(Debug)]
#[non_exhaustive]
pub struct ObservedModelTexture<'a> {
    /// Decoded image and its actual header and pixel spans.
    pub decoded: ObservedPreviewImage<'a>,
    /// Complete raw and normalized source header metadata.
    pub metadata: DdsSourceInfo,
    /// Actual zero-based mip after the model loader's size negotiation.
    pub level: u32,
    /// Whether the alpha header reduced the requested mip index.
    pub alpha_limits_level: bool,
    /// Whether the decoded alpha channel carries data.
    pub has_alpha: bool,
    /// Whether the selected alpha channel is available for packed shader data.
    pub has_packed_alpha: bool,
    /// Embedded opacity of a premultiplied colour surface before a separate alpha merge.
    pub embedded_opacity: Option<Vec<u8>>,
    /// Original effective transfer and the encoding of the decoded RGB samples.
    pub transfer: (DdsTransfer, DdsPngEncoding),
}

struct OpenTexture<'a> {
    texture: Texture<'a>,
    level: u32,
    size: (u32, u32),
    alpha_limits_level: bool,
}

impl<'a> ArchiveTextures<'_, 'a> {
    /// Loads a model texture and captures the header and mip used by that same decode.
    ///
    /// # Errors
    /// Returns the normal model texture lookup, geometry or decode error.
    pub fn load_observed(
        &self,
        path: &str,
        mip: u32,
    ) -> Result<ObservedModelTexture<'a>, TextureLoadError> {
        let opened = self.open(path, mip)?;
        let texture = &opened.texture;

        let (decoded, embedded_opacity) = texture
            .decode_model_mip_observed(opened.level)
            .map_err(|error| TextureLoadError::Unreadable(describe(&error)))?;
        let format = texture.header().format();
        let bc1_uses_alpha = matches!(format, TextureFormat::Dxgi(DxgiFormat(70..=72)))
            && decoded
                .image()
                .pixels()
                .as_chunks::<4>()
                .0
                .iter()
                .any(|pixel| pixel[3] != u8::MAX);
        let has_packed_alpha = texture.has_alpha_tail() || format_has_alpha(format);
        let has_alpha = has_packed_alpha || bc1_uses_alpha;
        let transfer = (
            decoded.inputs.source_transfer(),
            decoded
                .inputs
                .png_encoding()
                .map_err(|error| TextureLoadError::Unreadable(describe(&error)))?,
        );
        Ok(ObservedModelTexture {
            decoded,
            metadata: texture.source_metadata(),
            level: opened.level,
            alpha_limits_level: opened.alpha_limits_level,
            has_alpha,
            has_packed_alpha,
            embedded_opacity,
            transfer,
        })
    }

    /// The engineering panel's specular reference lacks the prefix of its normal and blend maps.
    fn image_path(&self, path: &str) -> String {
        const SPEC: &str =
            "textures/squadron42/panel/gen_metal_engineering_panel_plain_shiny_a_spec.dds";
        const PACKED: &str =
            "Data/textures/squadron42/panel/ms_gen_metal_engineering_panel_plain_shiny_a_spec.dds";
        let requested = archive_path(path);
        if path.eq_ignore_ascii_case(SPEC)
            && matches!(dds::unique(self.index, &requested), Ok(None))
            && matches!(dds::unique(self.index, PACKED), Ok(Some(_)))
        {
            return PACKED.to_owned();
        }
        requested
    }

    /// Opens the texture at `path` and returns it with the mip `mip` selects and that mip's
    /// size, after checking it is one image within the pixel limit.
    fn open(&self, path: &str, mip: u32) -> Result<OpenTexture<'a>, TextureLoadError> {
        let entry = self.image_path(path);
        let texture = Texture::from_index(self.index, &entry).map_err(|error| match error {
            ConversionError::UnknownEntry(_) => TextureLoadError::NotFound,
            other => TextureLoadError::Unreadable(describe(&other)),
        })?;
        let header = texture.header();
        if header.surfaces() > 1 || header.depth() > 1 {
            return Err(TextureLoadError::Unreadable(
                "the texture is a cubemap, array or volume, not one image".to_owned(),
            ));
        }
        let tail = texture
            .alpha_tail()
            .transpose()
            .map_err(|error| TextureLoadError::Unreadable(describe(&error)))?;
        let selection = mip_selection::select(header, tail.as_ref().map(Texture::header), mip)
            .map_err(|error| TextureLoadError::Unreadable(error.to_string()))?;
        Ok(OpenTexture {
            texture,
            level: selection.level,
            size: selection.size,
            alpha_limits_level: selection.cause == mip_selection::MipSelectionCause::Tail,
        })
    }
}

impl TextureLoader for ArchiveTextures<'_, '_> {
    fn has_split_alpha(&self, path: &str) -> bool {
        let base = self.image_path(path);
        matches!(dds::unique(self.index, &format!("{base}.a")), Ok(Some(_)))
    }

    fn dds_directory_digest(&self, path: &str) -> Option<[u8; 32]> {
        let base = self.image_path(path);
        let header = dds::unique(self.index, &base).ok()??;
        if !header.is_sha256_verified()
            || dds::unique(self.index, &format!("{base}.a"))
                .ok()?
                .is_some()
        {
            return None;
        }
        let mut digest = Sha256::new();
        digest.update(header.sha256()?);
        let mut ended = false;
        // A 32-bit DDS extent has at most 32 distinct mip levels.
        for part in 1..=u32::BITS {
            let name = format!("{base}.{part}");
            if dds::unique(self.index, &format!("{name}a")).ok()?.is_some() {
                return None;
            }
            if let Some(entry) = dds::unique(self.index, &name).ok()? {
                if ended || !entry.is_sha256_verified() {
                    return None;
                }
                digest.update(entry.sha256()?);
            } else {
                ended = true;
            }
        }
        Some(digest.finalize().into())
    }

    fn load(&self, path: &str, mip: u32) -> Result<LoadedTexture, TextureLoadError> {
        let observed = self.load_observed(path, mip)?;
        let (association, split) = observed.decoded.inputs.source_alpha();
        let image = observed.decoded.into_image();
        loaded_texture(
            image,
            observed.transfer,
            (association, split),
            observed.has_alpha,
            observed.has_packed_alpha,
            observed.embedded_opacity,
        )
    }

    fn dimensions(&self, path: &str, mip: u32) -> Result<Option<(u32, u32)>, TextureLoadError> {
        self.open(path, mip).map(|opened| Some(opened.size))
    }
}

fn loaded_texture(
    image: p4kx_texture::RgbaImage,
    (declared, encoding): (DdsTransfer, DdsPngEncoding),
    (association, split): (p4kx_texture::DdsAlphaAssociation, bool),
    opacity: bool,
    packed: bool,
    embedded_opacity: Option<Vec<u8>>,
) -> Result<LoadedTexture, TextureLoadError> {
    let loaded = LoadedTexture::new(image, packed)
        .with_dds_transfer(declared, encoding)
        .with_dds_alpha(association, opacity);
    if split {
        loaded
            .with_split_alpha(embedded_opacity)
            .map_err(|error| TextureLoadError::Unreadable(describe(&error)))
    } else {
        Ok(loaded)
    }
}

/// Returns whether pixels of `format` have an alpha channel that holds data.
fn format_has_alpha(format: TextureFormat) -> bool {
    match format {
        TextureFormat::Dxgi(dxgi) => DXGI_WITH_ALPHA.contains(&dxgi.0),
        TextureFormat::L8A8 => true,
        _ => false,
    }
}

/// Returns the message of `error` and of its sources, separated by colons.
fn describe(error: &dyn Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(inner) = source {
        text.push_str(": ");
        text.push_str(&inner.to_string());
        source = inner.source();
    }
    text
}
