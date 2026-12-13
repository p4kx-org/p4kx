// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use anyhow::Result;
use p4kx_extraction::texture_preview::{self, PreviewHeaderEvidence};
use p4kx_extraction::{
    ConversionError, DdsHeaderField, DdsSourceInfo, FieldOrigin, FieldOrigins, FieldPath,
    ProvenanceMode, SourceInventory, SourceUseRole, SourceUses, Texture,
};
use serde::Serialize;

#[derive(Serialize)]
pub(crate) struct Origins {
    field_origins: FieldOrigins,
    #[serde(skip_serializing_if = "Option::is_none")]
    provenance: Option<SourceInventory>,
}

pub(crate) fn capture(
    texture: &Texture<'_>,
    dds: &DdsSourceInfo,
    tail: Option<&Result<Texture<'_>, ConversionError>>,
    tail_metadata: Option<&DdsSourceInfo>,
    mode: ProvenanceMode,
) -> Result<Origins> {
    let uses = SourceUses::with_compact_use_refs_for(mode);
    let mut fields = FieldOrigins::new();
    let header = texture.preview_header_evidence(&uses)?;
    texture_preview::dds_info_origins(
        &mut fields,
        &FieldPath::parse("/source_metadata")?,
        dds,
        &header,
        &uses,
    )?;
    insert(&mut fields, "/texture", header.path_origin(&uses)?)?;
    header_fields(&mut fields, &header, &uses)?;
    tail_fields(&mut fields, &header, tail, tail_metadata, &uses)?;
    let provenance = (mode == ProvenanceMode::Full)
        .then(|| uses.freeze())
        .transpose()?;
    Ok(Origins {
        field_origins: fields,
        provenance,
    })
}

fn header_fields(
    fields: &mut FieldOrigins,
    header: &PreviewHeaderEvidence,
    uses: &SourceUses,
) -> Result<()> {
    use DdsHeaderField::{ArraySize, Depth, Faces, Format, Height, MipCount, Width};
    for (path, word) in [
        ("/format", Format),
        ("/width", Width),
        ("/height", Height),
        ("/depth", Depth),
        ("/mip_count", MipCount),
        ("/faces", Faces),
        ("/cubemap", Faces),
        ("/array_size", ArraySize),
    ] {
        insert(fields, path, capture_words(header, &[word], uses)?)?;
    }
    insert(fields, "/parts", part_origin(header, uses)?)
}

fn tail_fields(
    fields: &mut FieldOrigins,
    color: &PreviewHeaderEvidence,
    tail: Option<&Result<Texture<'_>, ConversionError>>,
    metadata: Option<&DdsSourceInfo>,
    uses: &SourceUses,
) -> Result<()> {
    match (tail, metadata) {
        (Some(Ok(tail)), Some(dds)) => {
            let header = tail.preview_header_evidence(uses)?;
            let base = FieldPath::parse("/alpha_tail/source_metadata")?;
            texture_preview::dds_info_origins(fields, &base, dds, &header, uses)?;
            insert(
                fields,
                "/alpha_tail/format",
                capture_words(&header, &[DdsHeaderField::Format], uses)?,
            )?;
            insert(fields, "/alpha_tail/parts", part_origin(&header, uses)?)?;
            insert(fields, "/alpha_tail/error", uses.origin(&[], true))?;
            let selectors = [
                color.name_use(SourceUseRole::Selector)?,
                header.name_use(SourceUseRole::Selector)?,
            ];
            let selection = uses.origin(&selectors, true);
            let contents = fields.iter().filter_map(|(path, origin)| {
                path.as_str().starts_with("/alpha_tail/").then_some(origin)
            });
            let aggregate =
                uses.origin_with_origins(std::iter::once(&selection).chain(contents), true)?;
            insert(fields, "/alpha_tail", aggregate)?;
        }
        (Some(Err(_)), _) => {
            for path in [
                "/alpha_tail",
                "/alpha_tail/format",
                "/alpha_tail/parts",
                "/alpha_tail/error",
            ] {
                insert(fields, path, uses.origin(&[], false))?;
            }
        }
        _ => insert(fields, "/alpha_tail", uses.origin(&[], false))?,
    }
    Ok(())
}

fn part_origin(header: &PreviewHeaderEvidence, uses: &SourceUses) -> Result<FieldOrigin> {
    use DdsHeaderField::{ArraySize, Depth, Faces, Format, Height, MipCount, Prefix, Width};
    let mut sources = header.header_uses(
        &[
            Prefix, Format, Width, Height, Depth, MipCount, Faces, ArraySize,
        ],
        SourceUseRole::Conversion,
    )?;
    sources.push(header.size_use()?);
    Ok(uses.origin(&sources, true))
}

fn capture_words(
    header: &PreviewHeaderEvidence,
    words: &[DdsHeaderField],
    uses: &SourceUses,
) -> Result<FieldOrigin> {
    let mut fields = header.header_uses(&[DdsHeaderField::Prefix], SourceUseRole::Selector)?;
    fields.extend(header.header_uses(words, SourceUseRole::Conversion)?);
    Ok(uses.origin(&fields, true))
}

fn insert(fields: &mut FieldOrigins, path: &str, origin: FieldOrigin) -> Result<()> {
    Ok(fields.insert(FieldPath::parse(path)?, origin)?)
}
