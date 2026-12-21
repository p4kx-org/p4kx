// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::texture_preview::ObservedModelTexture;
use p4kx_extraction::{
    DdsSourceInfo, FieldOrigins, FieldOriginsSeed, OriginReaderLimits, SourceInventory, SourceUses,
};
use p4kx_gltf::{LoadedTexture, TextureLoadError, TextureLoader};
use p4kx_texture::{DdsAlphaAssociation, DdsAlphaTransform, DdsPngTransform, DdsTransfer};
use schemars::JsonSchema;
use serde::de::DeserializeSeed as _;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::texture_encoding::TextureMode;
use crate::texture_field_origins;
use crate::{PackageError, PackageResult, PackageWriteContext, TextureChannelTransform};

/// Same-read DDS source metadata and provenance for one written texture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct TextureSourceMetadata {
    /// Shared raw and normalized DDS header projection.
    pub dds: DdsSourceInfo,
    /// The mip actually written by the package loader.
    pub mip_level: u32,
    /// RGB transfer proved for the output PNG, independent of importer fallback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_transfer: Option<DdsTransfer>,
    /// Channel processing used to represent the DDS samples in the PNG.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub png_transform: Option<DdsPngTransform>,
    /// Additional channel handling selected by the material role.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_transform: Option<TextureChannelTransform>,
    /// RGB unassociation applied for straight opacity output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alpha_transform: Option<DdsAlphaTransform>,
    /// Source origins relative to this metadata object; /image refers to the encoded PNG.
    #[serde(deserialize_with = "read_field_origins")]
    pub field_origins: FieldOrigins,
    /// Read and directory inputs referenced by the immediate origins.
    #[schemars(with = "SourceInventory")]
    pub provenance: Value,
}

type Loaded = (
    LoadedTexture,
    Option<Box<TextureSourceMetadata>>,
    DdsTransfer,
);

pub(crate) fn load(
    loader: &dyn TextureLoader,
    path: &str,
    mip: u32,
    mode: TextureMode,
    context: &PackageWriteContext<'_>,
) -> PackageResult<Result<Loaded, TextureLoadError>> {
    if let Some(archive) = context.shader_source
        && path == crate::shader_graphs::volume::HUE_TABLE
    {
        return Ok(crate::shader_graphs::volume::read(archive)
            .map(|texture| (texture, None, DdsTransfer::Linear))
            .map_err(TextureLoadError::Unreadable));
    }
    let Some(source) = context.texture_source else {
        return Ok(loader.load(path, mip).map(|image| {
            let transfer = image.decoded_transfer();
            (image, None, transfer)
        }));
    };
    context.check()?;
    let observed = match source.load_observed(path, mip) {
        Ok(observed) => observed,
        Err(error) => return Ok(Err(error)),
    };
    context.check()?;
    loaded_with_metadata(observed, mode).map(Ok)
}

fn loaded_with_metadata(
    observed: ObservedModelTexture<'_>,
    mode: TextureMode,
) -> PackageResult<Loaded> {
    let uses = SourceUses::with_compact_use_refs();
    let evidence = observed.decoded.evidence(&uses).map_err(metadata_error)?;
    let dds = observed.metadata;
    let decoded = observed.decoded.png_encoding().map_err(metadata_error)?;
    let association = dds
        .alpha_association
        .unwrap_or(DdsAlphaAssociation::Unknown);
    let available_alpha = if mode.uses_colour_samples() {
        observed.has_alpha
    } else {
        observed.has_packed_alpha
    };
    let has_alpha = mode.uses_alpha(available_alpha, association, evidence.alpha.is_some());
    let alpha_transform = mode.opacity_transform(association, decoded.transfer);
    let transfer = mode.tag(decoded.transfer);
    let encoding = mode.origin_encoding(decoded);
    let mut field_origins =
        texture_field_origins::capture(&dds, &evidence, observed.alpha_limits_level, &uses)?;
    texture_field_origins::insert(
        &mut field_origins,
        "/image",
        texture_field_origins::image_origin(&evidence, encoding, alpha_transform, &uses)?,
    )?;
    texture_field_origins::output_fields(&mut field_origins, &evidence, encoding, &uses)?;
    if alpha_transform != DdsAlphaTransform::Preserve {
        texture_field_origins::alpha_transform(&mut field_origins, &evidence, &uses)?;
    }
    let provenance =
        serde_json::to_value(uses.freeze().map_err(metadata_error)?).map_err(metadata_error)?;
    let metadata = TextureSourceMetadata {
        dds,
        mip_level: observed.level,
        output_transfer: Some(transfer),
        png_transform: Some(encoding.transform),
        channel_transform: Some(mode.channel_transform()),
        alpha_transform: (alpha_transform != DdsAlphaTransform::Preserve)
            .then_some(alpha_transform),
        field_origins,
        provenance,
    };
    let mut image = observed.decoded.into_image();
    if let Some(opacity) = observed.embedded_opacity {
        alpha_transform
            .image_with_opacity(decoded.transfer, &mut image, &opacity)
            .map_err(metadata_error)?;
    } else {
        alpha_transform.image(decoded.transfer, &mut image);
    }
    let image = LoadedTexture::new(image, has_alpha);
    Ok((image, Some(Box::new(metadata)), decoded.transfer))
}

pub(super) fn metadata_error<E: std::error::Error + Send + Sync + 'static>(
    error: E,
) -> PackageError {
    PackageError::TextureEvidence(Box::new(error))
}

pub(crate) fn read_field_origins<'de, D: serde::Deserializer<'de>>(
    source: D,
) -> Result<FieldOrigins, D::Error> {
    // One fixed DDS header, one selected mip, and two possible physical texture branches.
    FieldOriginsSeed::new(OriginReaderLimits {
        fields: 512,
        metadata_bytes: 1 << 20,
        path_bytes: 256,
        field_uses: 128,
        reference_bytes: 64,
    })
    .deserialize(source)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use p4kx_gltf::{LoadedTexture, TextureLoadError, TextureLoader};
    use p4kx_texture::{DdsPngEncoding, DdsTransfer, DxgiFormat, RgbaImage, TextureFormat};

    use crate::texture_encoding::TextureMode;
    use crate::{PackageWriteContext, TextureEncoding};

    const RGBA16_FLOAT: TextureFormat = TextureFormat::Dxgi(DxgiFormat(10));

    struct Swatch(Option<TextureFormat>);

    impl TextureLoader for Swatch {
        fn load(&self, _path: &str, _mip: u32) -> Result<LoadedTexture, TextureLoadError> {
            let image = RgbaImage::new(1, 1, vec![128, 64, 16, 255])
                .map_err(|error| TextureLoadError::Unreadable(error.to_string()))?;
            let texture = LoadedTexture::new(image, false);
            let Some(format) = self.0 else {
                return Ok(texture);
            };
            let decoded = DdsPngEncoding::of(format, DdsTransfer::Linear);
            Ok(texture.with_dds_transfer(DdsTransfer::Linear, decoded))
        }
    }

    #[test]
    fn standalone_png_uses_decoded_transfer_only_for_colour_roles()
    -> Result<(), Box<dyn std::error::Error>> {
        let observed = AtomicBool::new(false);
        let context = PackageWriteContext::standalone(&|| false, &observed);
        let linear = Swatch(Some(TextureFormat::Bgr8));
        let hdr = Swatch(Some(RGBA16_FLOAT));
        let unmarked = Swatch(None);
        let colour = (DdsTransfer::Linear, TextureEncoding::LinearColour);
        let srgb = (DdsTransfer::Srgb, TextureEncoding::Srgb);
        let data = (DdsTransfer::Unknown, TextureEncoding::Data);
        for (loader, mode, expected) in [
            (&linear, TextureMode::Colour, colour),
            (&linear, TextureMode::Specular, colour),
            (&hdr, TextureMode::Specular, srgb),
            (&hdr, TextureMode::Normal { gloss: false }, data),
            (&hdr, TextureMode::Data, data),
            (&unmarked, TextureMode::Specular, data),
        ] {
            let (_, metadata, transfer) = super::load(loader, "panel.dds", 0, mode, &context)??;
            assert!(
                metadata.is_none(),
                "standalone load has no archive evidence"
            );
            let actual = (mode.tag(transfer), mode.encoding(transfer));
            assert_eq!(actual, expected, "{mode:?} PNG tag and importer encoding");
        }
        Ok(())
    }
}
