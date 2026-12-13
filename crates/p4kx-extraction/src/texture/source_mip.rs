// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;

use p4kx_texture::{LocatedMip, MipPayloadLocation, read_mip_with_location};

use super::texture::Texture;
use crate::ConversionError;
use crate::source::SourceReader;
use crate::texture_parts::{PartReader, Parts};
use crate::texture_preview_png::input::{DiskSelection, TexturePreviewInput};
use crate::texture_siblings::{CapturedPart, Replay};

#[cfg(test)]
#[path = "source_mip_tests.rs"]
mod tests;

pub(super) fn read<'a>(
    texture: &Texture<'a>,
    level: u32,
    captured: Option<&CapturedPart>,
) -> Result<(LocatedMip, TexturePreviewInput<'a, MipPayloadLocation>), ConversionError> {
    let mut header = texture.open_header()?;
    let archive_observation = matches!(texture.parts(), Parts::Source { header, .. } if header.observed_entry().is_some());
    let file_input =
        !archive_observation && matches!(&header, PartReader::Source(SourceReader::File(_)));
    let captured = if let Some(part) = captured {
        let part_count = texture
            .part_count()
            .map_err(|error| ConversionError::of_texture(texture.name(), error))?;
        (level < part_count
            && part.index() == part_count - level
            && texture.header().mip_size(level) == Some(part.data().len() as u64))
        .then_some(part)
    } else {
        None
    };
    let file_read = RefCell::new(None);
    let siblings = Replay {
        parts: texture.parts(),
        captured,
        file_read: file_input.then_some(&file_read),
    };
    let mip = read_mip_with_location(&mut header, texture.header_size(), &siblings, level)
        .map_err(|error| ConversionError::of_texture(texture.name(), error))?;
    let input = if file_input {
        TexturePreviewInput::from_disk(
            mip.raw_header,
            mip.payload,
            header.file_origin(),
            file_read.into_inner(),
            DiskSelection {
                raw: texture.raw_header(),
                input: texture.disk_header_origin().cloned(),
            },
        )
    } else {
        TexturePreviewInput::of_read(texture.parts(), mip.raw_header, mip.payload)
    };
    Ok((mip, input))
}
