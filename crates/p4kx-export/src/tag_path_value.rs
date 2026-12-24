// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fmt;

use p4kx_extraction::{EvidenceMode, SourceUses, SourceValue, SourcedValue, Tag};
use serde::{Serialize, Serializer};

use super::path_row::{TagPathParent, TagPathRow};
use crate::export_ledger::ExportAccountingError;
use crate::guid_text::CatalogGuid;

/// One selected path borrowing the query's graph without retaining lineage receipts.
pub struct TagPathValue<'tree> {
    tag: Tag<'tree>,
    uses: &'tree SourceUses,
    depth: u32,
    owner: Header,
    parent: Option<Header>,
}

struct Header {
    guid: SourcedValue<CatalogGuid>,
    record_index: SourcedValue<u32>,
}

impl Header {
    fn read(tag: Tag<'_>, uses: &SourceUses) -> Result<Self, ExportAccountingError> {
        let index = tag
            .record_index()
            .ok_or(ExportAccountingError::ConflictingTagTrace)?;
        let identity = SourceValue::Present((CatalogGuid(tag.guid()), index));
        let (guid, record_index) = uses.value(identity, &[], false).unzip();
        Ok(Self { guid, record_index })
    }
}

impl<'tree> TagPathValue<'tree> {
    pub(crate) fn try_new(
        tag: Tag<'tree>,
        uses: &'tree SourceUses,
    ) -> Result<Self, ExportAccountingError> {
        if uses.evidence_mode() != EvidenceMode::ValuesOnly {
            return Err(ExportAccountingError::ConflictingTagTrace);
        }
        Ok(Self {
            tag,
            uses,
            depth: u32::try_from(tag.depth())
                .map_err(|_| ExportAccountingError::ConflictingTagTrace)?,
            owner: Header::read(tag, uses)?,
            parent: tag
                .parent()
                .map(|parent| Header::read(parent, uses))
                .transpose()?,
        })
    }

    /// Materializes this path's text on demand with unassessed fields.
    #[must_use]
    pub fn fields(&self) -> TagPathRow<'_> {
        let parent =
            self.parent
                .as_ref()
                .map_or(TagPathParent::Root, |header| TagPathParent::Tag {
                    guid: &header.guid,
                    record_index: &header.record_index,
                });
        TagPathRow::new(
            &self.owner.guid,
            &self.owner.record_index,
            self.value(self.tag.path_view().to_string()),
            self.value(self.depth),
            self.value(self.tag.is_listed()),
            self.value(parent),
        )
    }

    fn value<T>(&self, value: T) -> SourcedValue<T> {
        self.uses.value(SourceValue::Present(value), &[], false)
    }
}

impl fmt::Debug for TagPathValue<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TagPathValue")
            .field("position", &self.tag.position())
            .finish_non_exhaustive()
    }
}

impl Serialize for TagPathValue<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.fields().serialize(serializer)
    }
}
