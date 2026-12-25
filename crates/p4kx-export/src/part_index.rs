// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Per-Record Item identities, fit labels and localized public names.

use p4kx_extraction::{EvidenceStatus, Guid, Language};

use super::{CanonicalText, PublicNameRef, ResourceNumber};
use crate::catalog_v3::catalog_item_components::item_definition::part_index_read::PartIndexRow;
use crate::{CatalogError, ExportAccountingError};

#[path = "part_values.rs"]
mod values;

pub use values::{PartNameValue, PartTextValue, PartValue, PartValueSummary};

/// A borrowed part identity and the first physical attachment's fit fields.
/// Missing fields are absent even when a later attachment supplies them.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct PartIndexEntry<'read, Name = CanonicalText<'read, PublicNameRef>> {
    /// Original Item GUID, shared by physical aliases.
    #[serde(serialize_with = "crate::guid_text::serialize_guid")]
    pub guid: Guid,
    /// Entity class label without its Record type prefix.
    pub class_name: Option<&'read str>,
    /// Public attachment name, or the first purchase name for an Item without an attachment.
    pub name: Option<&'read Name>,
    /// Original attachment type label.
    pub item_type: Option<&'read str>,
    /// Original attachment subtype label.
    pub item_subtype: Option<&'read str>,
    /// Attachment size retaining its source representation.
    pub size: Option<&'read ResourceNumber>,
    /// Attachment grade retaining its source representation.
    pub grade: Option<&'read ResourceNumber>,
    /// Authored tags offered by the part.
    pub tags: Option<&'read str>,
    /// Authored tags required of the receiving port.
    pub required_tags: Option<&'read str>,
    /// Present when the visitor skipped field and translation assessments.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<EvidenceStatus>,
}

impl<'read> PartIndexEntry<'read> {
    pub(super) fn read(
        rows: &'read [PartIndexRow<'read>],
        public_name: impl FnOnce(&PublicNameRef) -> Option<&'read CanonicalText<'read, PublicNameRef>>,
    ) -> Result<Self, CatalogError> {
        let [row] = rows else {
            return Err(ExportAccountingError::ConflictingSourceDatum.into());
        };
        let guid = row
            .identity
            .guid
            .value()
            .ok_or(ExportAccountingError::MissingFieldInspection)?;
        let fields = row.fit.as_ref();
        Ok(Self {
            guid: guid.get(),
            class_name: row
                .identity
                .class_name
                .value()
                .copied()
                .filter(|label| !label.is_empty()),
            name: row.name.as_ref().and_then(public_name),
            item_type: fields.and_then(|value| value.item_type.value().copied()),
            item_subtype: fields.and_then(|value| value.item_subtype.value().copied()),
            size: fields.and_then(|value| value.size.value()),
            grade: fields.and_then(|value| value.grade.value()),
            tags: fields.and_then(|value| value.tags.value().copied()),
            required_tags: fields.and_then(|value| value.required_tags.value().copied()),
            evidence: None,
        })
    }

    pub(super) fn complete(&self, languages: &[Language]) -> bool {
        self.guid != Guid::default()
            && self.class_name.is_some()
            && self.item_type.is_some_and(|label| !label.is_empty())
            && self.item_subtype.is_some()
            && self.size.is_some()
            && self.grade.is_some()
            && self.tags.is_some()
            && self.required_tags.is_some()
            && self
                .name
                .is_some_and(|name| has_translations(name, languages))
    }
}

fn has_translations(name: &CanonicalText<'_, PublicNameRef>, languages: &[Language]) -> bool {
    let Some(translations) = name.translations().value() else {
        return false;
    };
    languages.iter().all(|language| {
        translations
            .get(language.code())
            .and_then(|forms| forms.display_text.value())
            .is_some_and(|text| !text.trim().is_empty())
    })
}
