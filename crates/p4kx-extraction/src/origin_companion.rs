// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use schemars::JsonSchema;
use serde::Serialize;

#[path = "origin_companion_spool.rs"]
pub(crate) mod spool;
#[path = "origin_companion_writer.rs"]
mod writer;

pub use writer::write_origin_companion;
pub(crate) use writer::{
    row, write_end, write_end_counts, write_inventory, write_selected_origin_companion,
    write_sources,
};

use crate::{
    DecimalU64, EvidenceMode, FieldOrigin, FieldPath, OriginArtifactDigest, OriginArtifactName,
    PhysicalSource, SourceUseDescription,
};

/// Format name of the portable standalone field-origin companion.
pub const SOURCE_ORIGIN_FORMAT: &str = "p4kx-source-origin";
/// Current format version of the standalone field-origin companion.
pub const SOURCE_ORIGIN_VERSION: &str = "1.0";

/// A file artifact or the raw stdout stream addressed by a companion.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
#[non_exhaustive]
pub enum OriginArtifactBinding {
    /// A sibling file identified by its relative basename and measured bytes.
    File {
        /// Exact relative artifact basename.
        path: OriginArtifactName,
        /// Actual written byte length and digest.
        #[serde(flatten)]
        digest: OriginArtifactDigest,
    },
    /// A directory whose committed files are bound by the artifact table.
    Directory,
    /// A raw stdout stream identified by its measured bytes.
    Stdout {
        /// Actual written byte length and digest.
        #[serde(flatten)]
        digest: OriginArtifactDigest,
    },
}

/// The XML value represented by one emitted byte range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum OriginXmlField {
    /// Opening element name.
    ElementName,
    /// Closing element name.
    ClosingElementName,
    /// Attribute name.
    AttributeName,
    /// Attribute value.
    AttributeValue,
    /// Element text.
    Text,
}

/// The Ogg page group represented by one emitted byte range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum OriginOggField {
    /// Pages containing the identification packet.
    Identification,
    /// Pages containing comments and any setup packet.
    CommentsAndSetup,
    /// Audio pages including the end-of-stream page.
    Audio,
}

/// The typed value represented by one emitted WAV byte range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum OriginWavField {
    /// RIFF body length.
    RiffLength,
    /// Format chunk body length.
    FormatLength,
    /// Generated PCM format tag.
    FormatTag,
    /// Channel count.
    Channels,
    /// Sample rate.
    SampleRate,
    /// Bytes per second.
    ByteRate,
    /// Bytes per PCM frame.
    BlockAlign,
    /// Bits per PCM sample.
    BitsPerSample,
    /// Extensible speaker mask.
    ChannelMask,
    /// Loop sample period.
    SamplePeriod,
    /// Number of emitted loops.
    LoopCount,
    /// First loop frame.
    LoopStart,
    /// Last loop frame.
    LoopEndInclusive,
    /// PCM data length.
    DataLength,
    /// PCM sample body.
    PcmSamples,
}

/// The exact datum within a bound standalone artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[non_exhaustive]
pub enum OriginOutputAddress {
    /// The entire payload of an opaque byte copy or output.
    OpaquePayload,
    /// One typed field in the emitted XML.
    XmlBytes {
        /// First byte in the emitted field.
        start: DecimalU64,
        /// First byte past the emitted field.
        end_exclusive: DecimalU64,
        /// Category of the emitted field.
        field: OriginXmlField,
    },
    /// One typed field in the emitted text.
    TextBytes {
        /// First byte in the emitted field.
        start: DecimalU64,
        /// First byte past the emitted field.
        end_exclusive: DecimalU64,
        /// Logical field carried by this text span.
        field: FieldPath,
    },
    /// A typed field at an exact JSON Pointer in the original artifact schema.
    JsonField {
        /// Exact field path.
        path: FieldPath,
    },
    /// A typed field in one emitted NDJSON line.
    NdjsonField {
        /// Zero-based line in the artifact.
        line: DecimalU64,
        /// JSON Pointer relative to that line's JSON value.
        path: FieldPath,
    },
    /// A field within the GLB JSON chunk.
    GlbJsonField {
        /// Exact JSON Pointer relative to the root of the JSON chunk.
        path: FieldPath,
    },
    /// The original DDS header bytes from the start of the artifact.
    DdsHeaderBytes {
        /// First byte past the DDS header.
        end_exclusive: DecimalU64,
    },
    /// One surface's mip bytes in the merged DDS artifact.
    DdsMipBytes {
        /// The mip level, with zero the largest.
        level: u32,
        /// Original DDS surface ordinal.
        surface: DecimalU64,
        /// First byte in the emitted mip.
        start: DecimalU64,
        /// First byte past the emitted mip.
        end_exclusive: DecimalU64,
    },
    /// One group of complete pages in the emitted Ogg stream.
    OggBytes {
        /// First byte in the emitted group.
        start: DecimalU64,
        /// First byte past the emitted group.
        end_exclusive: DecimalU64,
        /// Category of the emitted group.
        field: OriginOggField,
    },
    /// One typed field in the emitted WAV.
    WavBytes {
        /// First byte in the emitted field.
        start: DecimalU64,
        /// First byte past the emitted field.
        end_exclusive: DecimalU64,
        /// Category of the emitted field.
        field: OriginWavField,
    },
    /// The bytes addressed by a buffer view in the GLB binary chunk.
    GlbBinaryBytes {
        /// Exact JSON Pointer to the buffer view.
        #[schemars(schema_with = "glb_buffer_view_path")]
        path: FieldPath,
        /// First byte of the view, relative to the start of the artifact.
        start: DecimalU64,
        /// First byte past the view, relative to the start of the artifact.
        end_exclusive: DecimalU64,
    },
}

fn glb_buffer_view_path(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "type": "string",
        "pattern": r"^/bufferViews/(0|[1-9][0-9]*)$"
    })
}

/// One JSONL row in a portable standalone source-origin companion.
#[derive(Serialize, JsonSchema)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
#[non_exhaustive]
pub enum OriginCompanionRow<'receipt> {
    /// Format and measured artifact binding.
    Header {
        /// Fixed format identifier.
        #[schemars(regex(pattern = "^p4kx-source-origin$"))]
        format: &'static str,
        /// Fixed wire version.
        #[schemars(regex(pattern = "^1[.]0$"))]
        format_version: &'static str,
        /// Exact bound artifact.
        binding: &'receipt OriginArtifactBinding,
    },
    /// One committed file in a directory companion's artifact table.
    Artifact {
        /// Exact relative basename.
        path: &'receipt OriginArtifactName,
        /// Actual written byte length and digest.
        #[serde(flatten)]
        digest: &'receipt OriginArtifactDigest,
    },
    /// Completes the ordered directory artifact table.
    ArtifactTableEnd {
        /// Number of committed file bindings.
        artifacts: DecimalU64,
    },
    /// One original physical source.
    Source {
        /// Shared physical evidence.
        source: &'receipt PhysicalSource,
    },
    /// One observed use of a physical source.
    SourceUse {
        /// Shared source-use evidence.
        source_use: &'receipt SourceUseDescription,
    },
    /// One emitted field with its immediate origin.
    Field {
        /// Exact artifact address.
        address: &'receipt OriginOutputAddress,
        /// Actual uses and derived immediate marker.
        #[serde(flatten, serialize_with = "checked_origin")]
        #[schemars(with = "FieldOrigin")]
        origin: &'receipt FieldOrigin,
    },
    /// One emitted field of the indicated committed file.
    ArtifactField {
        /// Zero-based position in the completed artifact table.
        artifact: DecimalU64,
        /// Exact address within that file.
        address: &'receipt OriginOutputAddress,
        /// Actual uses and derived immediate marker.
        #[serde(flatten, serialize_with = "checked_origin")]
        #[schemars(with = "FieldOrigin")]
        origin: &'receipt FieldOrigin,
    },
    /// Explicit completion and observed row counts.
    End {
        /// Number of original source rows.
        sources: DecimalU64,
        /// Number of original use rows.
        source_uses: DecimalU64,
        /// Number of addressed output fields.
        fields: DecimalU64,
    },
}

fn checked_origin<S: serde::Serializer>(
    origin: &FieldOrigin,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    if origin.evidence_mode() == EvidenceMode::ValuesOnly {
        return Err(serde::ser::Error::custom(
            "unassessed field in origin companion",
        ));
    }
    origin.serialize(serializer)
}

impl<'receipt> OriginCompanionRow<'receipt> {
    /// Constructs the fixed wire header for the measured artifact.
    #[must_use]
    pub const fn header(binding: &'receipt OriginArtifactBinding) -> Self {
        Self::Header {
            format: SOURCE_ORIGIN_FORMAT,
            format_version: SOURCE_ORIGIN_VERSION,
            binding,
        }
    }
}
