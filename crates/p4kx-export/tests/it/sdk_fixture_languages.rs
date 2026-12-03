// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::CatalogLanguageSelection;

pub(super) const NO_LANGUAGES: CatalogLanguageSelection<'static> =
    CatalogLanguageSelection::Selected(&[]);
