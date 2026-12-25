// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;
use std::fmt::Write as _;
use std::mem;

use sha2::{Digest, Sha256};

use crate::source_inventory::PhysicalSourceRef;
use crate::source_use::{
    InputScope, LocationView, PhysicalXmlSite, SourceLocation, SourceUseRef, SourceUseRole,
    Subresource,
};
use crate::use_key::UseKey;

pub(crate) const RECORD_PATH_TEXT_RANGES: &str = "dataforgeRecordPathTextRanges";

// A long, caller-supplied field must not size the registry for its entire lifetime.
const MAX_RETAINED_KEY_BYTES: usize = 256;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CoordinateEncoding {
    Standard,
    FieldStatistics,
}

pub(crate) enum UseReferences {
    Full,
    CompactOrdinals(CompactUseRefs),
    CompactCoordinates {
        encoding: CoordinateEncoding,
        scratch: String,
    },
}

#[derive(Default)]
pub(crate) struct CompactUseRefs {
    aliases: HashMap<Box<str>, SourceUseRef>,
    batch: Option<u64>,
}

impl UseReferences {
    pub(crate) const fn coordinates(encoding: CoordinateEncoding) -> Self {
        Self::CompactCoordinates {
            encoding,
            scratch: String::new(),
        }
    }

    pub(crate) fn ordinal() -> Self {
        Self::CompactOrdinals(CompactUseRefs::default())
    }

    pub(crate) fn batched() -> Self {
        Self::CompactOrdinals(CompactUseRefs {
            batch: Some(0),
            ..CompactUseRefs::default()
        })
    }

    #[must_use]
    pub(crate) const fn is_batched(&self) -> bool {
        matches!(self, Self::CompactOrdinals(compact) if compact.batch.is_some())
    }

    pub(crate) fn advance_batch(&mut self) -> std::io::Result<()> {
        let Self::CompactOrdinals(compact) = self else {
            return Err(std::io::Error::other(
                "source inventory does not support batches",
            ));
        };
        compact.batch = Some(
            compact
                .batch
                .and_then(|batch| batch.checked_add(1))
                .ok_or_else(|| std::io::Error::other("origin batch index exceeds u64"))?,
        );
        compact.aliases.clear();
        Ok(())
    }

    #[must_use]
    pub(crate) fn key(
        &mut self,
        source: &PhysicalSourceRef,
        scope: InputScope,
        role: SourceUseRole,
        location: LocationView<'_>,
    ) -> UseKey<'_> {
        if let Self::CompactCoordinates { encoding, scratch } = self {
            return encode_with(scratch, *encoding, source, scope, role, location);
        }
        let source = source.as_str();
        let location = location.key();
        let text = format!(
            "u{}:{source}:{}:{}:{location}",
            source.len(),
            scope.key(),
            role.key()
        );
        let Self::CompactOrdinals(compact) = self else {
            let location_start = text.len() - location.len();
            return UseKey::Full {
                text,
                location_start,
            };
        };
        if let Some(id) = compact.aliases.get(text.as_str()) {
            return UseKey::Ordinal(id.clone());
        }
        let ordinal = compact.aliases.len();
        let id = SourceUseRef::registered(compact.batch.map_or_else(
            || format!("u{ordinal}"),
            |batch| format!("u{batch}.{ordinal}"),
        ));
        compact.aliases.insert(text.into_boxed_str(), id.clone());
        UseKey::Ordinal(id)
    }
}

#[cfg(test)]
#[must_use]
pub(crate) fn encode(
    source: &PhysicalSourceRef,
    scope: InputScope,
    role: SourceUseRole,
    location: LocationView<'_>,
) -> SourceUseRef {
    encode_with(
        &mut String::new(),
        CoordinateEncoding::Standard,
        source,
        scope,
        role,
        location,
    )
    .into_registered()
}

#[must_use]
fn encode_with<'scratch>(
    key: &'scratch mut String,
    encoding: CoordinateEncoding,
    source: &PhysicalSourceRef,
    scope: InputScope,
    role: SourceUseRole,
    location: LocationView<'_>,
) -> UseKey<'scratch> {
    let scope = match scope {
        InputScope::Payload => 'p',
        InputScope::ArchiveDirectoryMetadata => 'd',
        InputScope::FileMetadata => 'f',
    };
    let role = match role {
        SourceUseRole::Payload => 'p',
        SourceUseRole::Selector => 's',
        SourceUseRole::Conversion => 'c',
        SourceUseRole::Attempted => 'a',
        SourceUseRole::Reference => 'r',
    };

    // Lengths count UTF-8 bytes. Numeric tokens end at a fixed separator.
    key.clear();
    key.push('c');
    append_counted(key, source.as_str());
    key.push(scope);
    key.push(role);
    match location {
        LocationView::Original(original) => append_location(key, original, encoding),
        LocationView::DataForgeField(site) => {
            append_dataforge(key, site.record_index, site.field);
        }
        LocationView::Subresource(site) => append_subresource(key, &site, encoding),
    }
    if key.capacity() > MAX_RETAINED_KEY_BYTES {
        UseKey::Owned(mem::take(key))
    } else {
        UseKey::Borrowed(key)
    }
}

fn append_dataforge(key: &mut String, record_index: u32, field: &str) {
    let _written = write!(key, "d{record_index}:{field}");
}

fn append_location(key: &mut String, location: &SourceLocation, encoding: CoordinateEncoding) {
    match location {
        SourceLocation::Opaque { reason } => {
            let _written = write!(key, "o{}", reason.key());
        }
        SourceLocation::DataForge {
            record_index,
            field,
        } => append_dataforge(key, *record_index, field),
        SourceLocation::LocalizationLookup { language, selector } => {
            key.push('q');
            append_counted(key, language.code());
            key.push_str(selector.as_str());
        }
        SourceLocation::ArchiveDirectoryPaths {
            start_entry_index,
            end_entry_index,
        } => {
            let _written = write!(
                key,
                "a{}:{}",
                start_entry_index.get(),
                end_entry_index.get()
            );
        }
        SourceLocation::ArchiveDirectoryTreePaths {
            start_entry_index,
            end_entry_index,
        } => {
            let _written = write!(
                key,
                "t{}:{}",
                start_entry_index.get(),
                end_entry_index.get()
            );
        }
        SourceLocation::Subresource {
            namespace,
            indices,
            field,
        } => append_subresource(
            key,
            &Subresource {
                namespace,
                indices,
                field,
            },
            encoding,
        ),
        SourceLocation::Metadata { field } => {
            key.push('m');
            key.push_str(field);
        }
    }
}

fn append_subresource(key: &mut String, site: &Subresource<'_>, encoding: CoordinateEncoding) {
    if encoding == CoordinateEncoding::FieldStatistics
        && let Some(tag) = statistics_location_tag(site)
    {
        key.push('g');
        key.push(tag);
        append_coordinates(key, site.indices);
        return;
    }
    let Subresource {
        namespace,
        indices,
        field,
    } = site;
    if *namespace == RECORD_PATH_TEXT_RANGES && *field == "text" {
        append_path_text_ranges(key, indices);
        return;
    }
    if (*namespace == "xml" && append_xml_location(key, indices, field))
        || append_physical_xml_location(key, namespace, indices, field)
    {
        return;
    }
    key.push('s');
    append_namespace(key, namespace);
    for index in *indices {
        let _written = write!(key, "{index}.");
    }
    key.push(':');
    key.push_str(field);
}

fn statistics_location_tag(site: &Subresource<'_>) -> Option<char> {
    // Each tag fixes the namespace, field and number of encoded unsigned coordinates.
    Some(match (site.namespace, site.field, site.indices) {
        ("dataforgePropertyDefinition", "instanceLayout", [_]) => 'p',
        ("dataforgePropertyDefinition", "targetedInstanceLayout", [_]) => 'q',
        ("dataforgePropertyDefinition", "name", [_]) => 'n',
        ("dataforgeStructDefinition", "firstProperty", [_]) => 'f',
        ("dataforgeStructDefinition", "parent", [_]) => 'h',
        ("dataforgeStructDefinition", "propertyCount", [_]) => 'c',
        ("dataforgeStructDefinition", "size", [_]) => 'z',
        ("dataforgeStructDefinition", "sourceType", [_]) => 'y',
        ("dataforgeDecodedBytes", "arrayHeader", [_, _]) => 'a',
        ("dataforgeDecodedBytes", "pointer", [_, _]) => 'r',
        ("dataforgeDecodedBytes", "slot", [_, _]) => 's',
        ("dataforgeDecodedBytes", "text", [_, _]) => 't',
        ("dataforgeDecodedBytes", "textTerminator", [_, _]) => 'e',
        ("dataforgeInstance", "selection", [_, _]) => 'i',
        _ => return None,
    })
}

fn append_path_text_ranges(key: &mut String, indices: &[u64]) {
    let mut digest = Sha256::new();
    for index in indices {
        digest.update(index.to_le_bytes());
    }
    key.push('b');
    for byte in digest.finalize() {
        let _written = write!(key, "{byte:02x}");
    }
}

fn append_xml_location(key: &mut String, indices: &[u64], field: &str) -> bool {
    let tag = match field {
        "$name" => 'n',
        "@pos" => 'p',
        "@rot" => 'r',
        "$absent:@pos" => 'a',
        "$absent:@rot" => 'b',
        _ => return false,
    };
    key.push('x');
    key.push(tag);
    append_coordinates(key, indices);
    true
}

fn append_physical_xml_location(
    key: &mut String,
    namespace: &str,
    indices: &[u64],
    field: &str,
) -> bool {
    let Some(site) = PhysicalXmlSite::new(namespace, indices, field) else {
        return false;
    };
    key.push('y');
    key.extend(site.tags());
    append_coordinates(key, indices);
    true
}

fn append_coordinates(key: &mut String, indices: &[u64]) {
    if let Some((&first, rest)) = indices.split_first() {
        append_coordinate(key, first);
        for &index in rest {
            key.push('.');
            append_coordinate(key, index);
        }
    }
}

fn append_coordinate(key: &mut String, index: u64) {
    const DIGIT_BITS: u32 = 6;
    const DIGIT_MASK: u8 = (1 << DIGIT_BITS) - 1;
    let higher = index >> DIGIT_BITS;
    if higher != 0 {
        append_coordinate(key, higher);
    }
    let [least_significant_byte, ..] = index.to_le_bytes();
    let character = match least_significant_byte & DIGIT_MASK {
        digit @ 0..=25 => b'A' + digit,
        digit @ 26..=51 => b'a' + (digit - 26),
        digit @ 52..=61 => b'0' + (digit - 52),
        62 => b'-',
        _ => b'_',
    };
    key.push(char::from(character));
}

fn append_counted(key: &mut String, value: &str) {
    let _written = write!(key, "{}:{value}", value.len());
}

fn append_namespace(key: &mut String, namespace: &str) {
    let tag = match namespace {
        "dataforgeValue" => 'v',
        "dataforgeRecordHeader" => 'h',
        "dataforgeStruct" => 's',
        "xml" => 'x',
        _ => {
            key.push('?');
            append_counted(key, namespace);
            return;
        }
    };
    key.push(tag);
}

#[cfg(test)]
#[path = "source_use_ref_encoding_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "source_use_ref_encoding_statistics_tests.rs"]
mod statistics_tests;
