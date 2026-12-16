// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use schemars::JsonSchema;
use serde::Serialize;

use super::canvas_bindings::CanvasBindings;
use super::canvas_styles::CanvasStyles;
use super::cockpit_displays::DisplayTables;
use super::{PhysicalComponents, ui_owner};
use crate::CatalogError;
use crate::catalog_table::CatalogTable;
use crate::schema_fields::every_field_required;

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub(super) struct UiTables<'source> {
    canvas_styles: CatalogTable<CanvasStyles<'source>>,
    canvas_bindings: CatalogTable<CanvasBindings<'source>>,
    ui_owners: CatalogTable<ui_owner::UiOwner<'source>>,
    #[serde(flatten)]
    cockpit: DisplayTables<'source>,
}

impl<'source> UiTables<'source> {
    pub(super) fn read(
        components: &mut PhysicalComponents<'_, '_, 'source>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            canvas_styles: components.canvas_styles()?,
            canvas_bindings: components.canvas_bindings()?,
            ui_owners: components.table(ui_owner::KIND, ui_owner::UiOwner::read)?,
            cockpit: DisplayTables::read(components)?,
        })
    }
}
