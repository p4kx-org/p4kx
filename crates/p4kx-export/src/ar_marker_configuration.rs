// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::Serialize;

use crate::CatalogError;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_v3::authored_fields::Observed;
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;
use crate::source_value_catalog::SourceArenaOutput;

pub(crate) const SOURCE_TYPE: &str = "Marker_Configuration";

/// One physical authored augmented-reality marker configuration.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct ArMarkerConfiguration<'source> {
    #[serde(flatten)]
    source: CanonicalRecordHeader<'source>,
    allow_screen_space_grouping: SourcedValue<bool>,
    authored_fields: SourceArenaOutput<'source>,
}

impl<'source> ArMarkerConfiguration<'source> {
    /// Returns the original physical Record identity.
    #[must_use]
    pub const fn header(&self) -> &CanonicalRecordHeader<'source> {
        &self.source
    }

    /// Returns the authored screen-space grouping flag when declared.
    #[must_use]
    pub const fn allow_screen_space_grouping(&self) -> &SourcedValue<bool> {
        &self.allow_screen_space_grouping
    }

    /// Returns original fields outside the typed projection.
    #[must_use]
    pub const fn authored_fields(&self) -> &SourceArenaOutput<'source> {
        &self.authored_fields
    }

    pub(super) fn read(
        source: CanonicalRecordHeader<'source>,
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let allow_screen_space_grouping = fields.boolean("allowScreenSpaceGrouping", notes)?;
        let authored_fields = fields.authored_members_except([(
            "allowScreenSpaceGrouping",
            allow_screen_space_grouping.state(),
        )])?;
        Ok(Self {
            source,
            allow_screen_space_grouping,
            authored_fields,
        })
    }
}
