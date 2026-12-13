// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::checkpoint::Checkpoint;
use crate::origin_contract::{OriginScope, OriginStream, OriginStreamSummary};
use crate::root_source_read::WirePresence;
use crate::{Index, MediaError, build_projection, origin_payload_read};

/// One canonical Index projection with no whole-Index-file hash claim.
pub(crate) struct IndexProjectionPayload {
    stream: OriginStream,
    bytes: Option<Vec<u8>>,
    fields: u64,
}

impl IndexProjectionPayload {
    pub(crate) fn open(
        index: &Index,
        stream: OriginStream,
        checkpoint: Checkpoint<'_>,
    ) -> Result<Option<Self>, MediaError> {
        let declared = index.field_origins.as_ref().is_some_and(|receipts| {
            receipts
                .streams
                .iter()
                .any(|summary| summary.stream == stream)
        });
        if !declared {
            return Ok(None);
        }
        let limit = index.limits.record_bytes;
        let bytes = match stream {
            OriginStream::IndexBuild => {
                if !index.source.build_present
                    || index
                        .source
                        .build
                        .as_ref()
                        .is_some_and(|build| !build.canonical_shape)
                {
                    return Err(invalid(
                        "declared Index Build scope has missing or unknown actual payload nodes",
                    ));
                }
                build_projection::bytes(&index.source.build.as_ref(), limit, checkpoint)?
            }
            OriginStream::IndexInstallationFlags => {
                if index.source.installation_flags_presence == WirePresence::Missing {
                    return Err(invalid("declared Index installation flags field is absent"));
                }
                build_projection::bytes(&index.source.installation_flags, limit, checkpoint)?
            }
            OriginStream::Records { .. } | OriginStream::Sources | OriginStream::Artifacts => {
                return Err(invalid("origin stream is not an Index projection"));
            }
        };
        Ok(Some(Self {
            stream,
            bytes: Some(bytes),
            fields: 0,
        }))
    }

    pub(crate) const fn stream(&self) -> OriginStream {
        self.stream
    }

    pub(crate) fn occurrence(
        &mut self,
        scope: &OriginScope,
        expected_hash: &str,
    ) -> Result<Vec<u8>, MediaError> {
        if scope.stream != self.stream || scope.ordinal.get() != 0 {
            return Err(invalid("Index projection stream or ordinal is invalid"));
        }
        let bytes = self
            .bytes
            .take()
            .ok_or_else(|| invalid("Index projection occurrence is duplicated"))?;
        origin_payload_read::verify_hash(&bytes, expected_hash)?;
        Ok(bytes)
    }

    pub(crate) fn fields(&mut self, count: u64) -> Result<(), MediaError> {
        self.fields = self
            .fields
            .checked_add(count)
            .ok_or_else(|| invalid("Index projection field count overflow"))?;
        Ok(())
    }

    pub(crate) fn finish(&self, summaries: &[OriginStreamSummary]) -> Result<(), MediaError> {
        let mut matches = summaries
            .iter()
            .filter(|summary| summary.stream == self.stream);
        let Some(summary) = matches.next() else {
            return Err(invalid("Index projection summary is absent"));
        };
        if self.bytes.is_some()
            || matches.next().is_some()
            || summary.occurrences.get() != 1
            || summary.fields.get() != self.fields
        {
            return Err(invalid(
                "Index projection summary disagrees with its actual payload",
            ));
        }
        Ok(())
    }
}

fn invalid(detail: &str) -> MediaError {
    MediaError::Destination(detail.into())
}
