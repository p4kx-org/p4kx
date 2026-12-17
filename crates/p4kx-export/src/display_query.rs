// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective reads of ordered cockpit display lists and localized views.

use p4kx_extraction::{Archive, CancelToken, DataForgeEntry};

use super::{ComponentDefinitionSnapshot, Query};
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use crate::catalog_v3::catalog_independent_configurations::cockpit_displays::DisplayViews;
use crate::catalog_v3::component_definition_sources::DisplayViewLists;

pub use crate::catalog_v3::catalog_independent_configurations::cockpit_displays::{
    DisplayCanvasOverride, DisplayView, DisplayViewGroup, DisplayViewList,
};

definition_query!(
    DisplayViewLists, DisplayViewList, DisplayViewListSnapshot, with_display_view_lists,
    with_display_view_lists_from, CatalogLanguageSelection::Selected(&[]);
);
definition_query!(
    DisplayViews, DisplayView, DisplayViewSnapshot, with_display_views,
    with_display_views_from, languages; languages
);
