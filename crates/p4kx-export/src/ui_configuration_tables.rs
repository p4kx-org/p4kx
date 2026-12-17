// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use schemars::JsonSchema;
use serde::Serialize;

use self::style_dependencies::StyleDependencies;
use super::canvas_bindings::CanvasBindings;
use super::canvas_styles::CanvasStyles;
use super::canvas_styles::{style_rules, ui_styles};
use super::cockpit_displays::DisplayTables;
use super::{PhysicalComponents, ui_owner};
use crate::CatalogError;
use crate::catalog_table::CatalogTable;
use crate::export_field_inspection::ConfigurationInspection;
use crate::schema_fields::every_field_required;

#[path = "style_dependencies.rs"]
mod style_dependencies;

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub(super) struct UiTables<'source> {
    ui_styles: CatalogTable<ui_styles::UiStyle<'source>>,
    ui_external_colors: CatalogTable<ui_styles::UiExternalColor<'source>>,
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
        let canvas_styles = components.canvas_styles()?;
        let mut linked = StyleDependencies::default();
        if components.options.filter.is_some() {
            for canvas in &canvas_styles.rows {
                linked.include_canvas(canvas);
            }
        }
        let ui_styles = components.linked_definition_table(
            style_rules::STYLE,
            ConfigurationInspection::UiStyles,
            &linked.styles,
            ui_styles::UiStyle::read,
        )?;
        if components.options.filter.is_some() {
            for style in &ui_styles.rows {
                linked.include_style(style);
            }
        }
        let ui_external_colors = components.linked_definition_table(
            ui_styles::EXTERNAL,
            ConfigurationInspection::UiExternalColors,
            &linked.colors,
            ui_styles::UiExternalColor::read,
        )?;
        Ok(Self {
            ui_styles,
            ui_external_colors,
            canvas_styles,
            canvas_bindings: components.canvas_bindings()?,
            ui_owners: components.table(ui_owner::KIND, ui_owner::UiOwner::read)?,
            cockpit: DisplayTables::read(components)?,
        })
    }
}
