// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::SourcedValue;

use super::ItemLocalization;
use crate::CatalogError;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_text_contract::PublicNameRef;
use crate::catalog_v3::authored_fields::Observed;
use crate::catalog_v3::authored_fields::locale_input::AuthoredLocaleInput;
use crate::source_fields::FieldError;

pub(super) fn read<'source>(
    source: Observed<'_, '_, '_, 'source>,
    projection: &CatalogProjection<'_, 'source>,
    notes: &mut Vec<FieldError>,
) -> Result<SourcedValue<ItemLocalization<'source>>, CatalogError> {
    with_name(
        source,
        projection,
        notes,
        |source, notes, name, name_input| {
            let (description, description_input) =
                source.protected_locale_input("Description", projection, notes)?;
            Ok(ItemLocalization {
                name,
                short_name: source.nonempty_public_name("ShortName", projection, notes)?,
                description,
                name_input,
                description_input,
            })
        },
    )
}

pub(super) fn with_name<'source, T>(
    source: Observed<'_, '_, '_, 'source>,
    projection: &CatalogProjection<'_, 'source>,
    notes: &mut Vec<FieldError>,
    retain: impl FnOnce(
        Observed<'_, '_, '_, 'source>,
        &mut Vec<FieldError>,
        SourcedValue<PublicNameRef>,
        AuthoredLocaleInput<'source>,
    ) -> Result<T, CatalogError>,
) -> Result<SourcedValue<T>, CatalogError> {
    source.declared_owned("Localization", notes, |locale, notes| {
        let (name, input) = locale.public_name_input("Name", projection, notes)?;
        retain(locale, notes, name, input)
    })
}
