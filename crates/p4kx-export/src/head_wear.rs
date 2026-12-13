// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Borrowed headwear settings from the concrete clothing type.

use super::Clothing;
use crate::source_value_catalog::authored_field::AuthoredMembers;
use crate::source_value_catalog::{AuthoredField, SourcePayload};

/// The settings on an authored `ClothingTypeHeadWear` instance.
#[derive(Clone, Copy, Debug)]
pub struct HeadWear<'row, 'source>(AuthoredMembers<'row, 'source>);

impl<'source> Clothing<'source> {
    /// Reads `Type`, returning a present `None` for another concrete clothing class.
    #[must_use]
    pub fn head_wear(&self) -> AuthoredField<'_, 'source, Option<HeadWear<'_, 'source>>> {
        let arena = self.source().additional_fields();
        AuthoredMembers::roots(arena).read("Type", |payload| {
            let SourcePayload::Struct {
                source_type,
                fields,
            } = payload
            else {
                return None;
            };
            Some(
                (*source_type.value()? == "ClothingTypeHeadWear")
                    .then_some(HeadWear(AuthoredMembers { arena, fields })),
            )
        })
    }
}

impl<'row, 'source> HeadWear<'row, 'source> {
    /// Reads the authored enum option without inferring a hair model.
    #[must_use]
    pub fn hair_tag(self) -> AuthoredField<'row, 'source, &'source str> {
        self.0.read("HairTag", |payload| match payload {
            SourcePayload::Enum { value } => Some(*value),
            _ => None,
        })
    }

    /// Reads the explicit facial hair setting, preserving a stored false.
    #[must_use]
    pub fn mask_facial_hair(self) -> AuthoredField<'row, 'source, bool> {
        self.0.read("maskFacialHair", |payload| match payload {
            SourcePayload::Boolean { value } => Some(*value),
            _ => None,
        })
    }
}
