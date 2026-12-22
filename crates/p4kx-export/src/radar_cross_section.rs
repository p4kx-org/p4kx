// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;
use schemars::JsonSchema;
use serde::Serialize;

use super::authored_damage::DamageVector;
use super::authored_fields::Observed;
use crate::CatalogError;
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;

const CROSS_SECTION_TYPES: &[&str] = &[
    "SSCSignatureSystemCrossSectionParams",
    "SSCSignatureSystemActorCrossSectionParams",
    "SSCSignatureSystemManualCrossSectionParams",
    "SSCSignatureSystemSDFCrossSectionParams",
];

/// The selected radar contact's authored cross-section declaration.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub struct RadarProperties {
    /// The concrete cross-section variant, including manual axes when declared.
    pub cross_section_params: SourcedValue<CrossSection>,
}

impl RadarProperties {
    pub(super) fn field(
        source: Observed<'_, '_, '_, '_>,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourcedValue<Self>, CatalogError> {
        source.strong_pointer_to(
            "radarProperties",
            "SSCRadarContactProperites",
            &["SSCRadarContactProperites"],
            notes,
            |contact, notes| {
                Ok(Self {
                    cross_section_params: CrossSection::field(contact, notes)?,
                })
            },
        )
    }
}

/// An authored cross-section alternative.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[schemars(transform = every_field_required)]
pub enum CrossSection {
    /// Base declaration without manual axes.
    Base,
    /// Actor-specific declaration.
    Actor,
    /// Explicit cross-section vector.
    Manual {
        /// The stored X, Y and Z values.
        cross_section: SourcedValue<Box<DamageVector>>,
    },
    /// Signed distance field without manual axes.
    Sdf,
}

impl CrossSection {
    pub(super) fn field(
        source: Observed<'_, '_, '_, '_>,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourcedValue<Self>, CatalogError> {
        source.strong_pointer_to(
            "crossSectionParams",
            "SSCSignatureSystemCrossSectionParams",
            CROSS_SECTION_TYPES,
            notes,
            Self::read,
        )
    }

    fn read(
        source: Observed<'_, '_, '_, '_>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(match source.source_type()? {
            "SSCSignatureSystemCrossSectionParams" => Self::Base,
            "SSCSignatureSystemActorCrossSectionParams" => Self::Actor,
            "SSCSignatureSystemManualCrossSectionParams" => Self::Manual {
                cross_section: source.inline_class(
                    "crossSection",
                    &["Vec3"],
                    notes,
                    |source, notes| DamageVector::read(source, notes).map(Box::new),
                )?,
            },
            "SSCSignatureSystemSDFCrossSectionParams" => Self::Sdf,
            _ => return Err(crate::ExportAccountingError::ConflictingSourceDatum.into()),
        })
    }
}
