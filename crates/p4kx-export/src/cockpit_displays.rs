// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Physical cockpit displays and their ordered view definitions.

use std::collections::BTreeSet;

use p4kx_extraction::{CancelToken, RecordTree, SourcedValue};
use schemars::JsonSchema;
use serde::Serialize;

use super::{AuthoredList, PhysicalComponents};
use crate::CatalogError;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_projection::{CatalogProjection, TextOwner};
use crate::catalog_read::scoped_source_read::ScopedSourceRead;
use crate::catalog_table::CatalogTable;
use crate::catalog_text_contract::GameTextRef;
use crate::catalog_v3::authored_fields::Observed;
use crate::catalog_v3::catalog_entity_component_read::ComponentKind;
use crate::catalog_v3::component_definition_sources::Definition;
use crate::catalog_v3::component_sources::physical_component;
use crate::catalog_v3::item_component_owner::ComponentOwner;
use crate::catalog_v3::referenced_definition_read;
use crate::export_field_inspection::ConfigurationInspection;
use crate::record_observation::RecordObservation;
use crate::schema_fields::every_field_required;
use crate::source_fields::FieldError;
use crate::source_value_catalog::SourceRecordReference;

const DASHBOARD: ComponentKind = ComponentKind {
    source_type: "SCItemSeatDashboardParams",
    inspection: ConfigurationInspection::SeatDashboards,
};
const PARAMS: &str = "SCItemSeatDashboardMFDParams";
pub(crate) const LIST: &str = "SMFDViewList";
const GROUP: &str = "SMasterModeMFDViewList";
const VIEW: &str = "SMFDView";
const OVERRIDE: &str = "SManufacturerMFDView";
const CANVAS: &str = super::canvas_styles::SOURCE_TYPE;

physical_component!(SeatDashboards, SeatDashboard, DASHBOARD);

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
pub(super) struct DisplayTables<'source> {
    seat_dashboards: CatalogTable<SeatDashboard<'source>>,
    display_view_lists: CatalogTable<DisplayViewList<'source>>,
    display_views: CatalogTable<DisplayView<'source>>,
}

impl<'source> DisplayTables<'source> {
    pub(super) fn read(
        components: &mut PhysicalComponents<'_, '_, 'source>,
    ) -> Result<Self, CatalogError> {
        let seat_dashboards = components.table(DASHBOARD, SeatDashboard::read)?;
        let lists = seat_dashboards
            .rows
            .iter()
            .filter_map(SeatDashboard::list_index)
            .collect::<BTreeSet<_>>();
        let display_view_lists = components.linked_definition_table(
            LIST,
            ConfigurationInspection::DisplayViewLists,
            &lists,
            DisplayViewList::read,
        )?;
        let views = display_view_lists
            .rows
            .iter()
            .flat_map(DisplayViewList::view_indices)
            .collect::<BTreeSet<_>>();
        let projection = components
            .projection
            .for_text_owner(TextOwner::DisplayViews);
        let display_views = components.linked_definition_table(
            VIEW,
            ConfigurationInspection::DisplayViews,
            &views,
            |_, header, fields, notes| DisplayView::read(header, fields, &projection, notes),
        )?;
        Ok(Self {
            seat_dashboards,
            display_view_lists,
            display_views,
        })
    }
}

/// Cockpit display selection on a physical seat dashboard component.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct SeatDashboard<'source> {
    /// Physical entity and original component slot.
    #[serde(flatten)]
    pub owner: ComponentOwner,
    /// Path of the dashboard entity.
    pub owner_record_path: SourcedValue<&'source str>,
    /// Authored multi-function display configuration.
    pub mfd_params: SourcedValue<DashboardDisplays<'source>>,
}

impl<'source> SeatDashboard<'source> {
    fn read(
        owner: ComponentOwner,
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            owner,
            owner_record_path: fields.owner_record_path()?,
            mfd_params: fields.declared_class_to(
                "MFDParams",
                PARAMS,
                notes,
                DashboardDisplays::read,
            )?,
        })
    }

    fn list_index(&self) -> Option<u32> {
        self.mfd_params
            .value()?
            .available_views
            .value()?
            .resolved_index()
    }
}

/// View-list link retained independently of the target's availability.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct DashboardDisplays<'source> {
    /// Original list reference, including its GUID when unresolved.
    pub available_views: SourcedValue<Box<SourceRecordReference<'source>>>,
}

impl<'source> DashboardDisplays<'source> {
    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            available_views: fields.record_link_to("availableViews", LIST, notes)?,
        })
    }
}

/// One physical display list with the authored master-mode groups.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct DisplayViewList<'source> {
    /// Source Record identity of the list.
    pub source: CanonicalRecordHeader<'source>,
    /// Groups in source order, including empty groups.
    pub views: AuthoredList<DisplayViewGroup<'source>>,
}

impl<'source> DisplayViewList<'source> {
    pub(in crate::catalog_v3) fn read(
        _: &'source str,
        source: CanonicalRecordHeader<'source>,
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            source,
            views: fields.class_array_to("views", GROUP, notes, DisplayViewGroup::read)?,
        })
    }

    fn view_indices(&self) -> impl Iterator<Item = u32> + '_ {
        self.views
            .value()
            .into_iter()
            .flatten()
            .filter_map(|group| group.value()?.master_mode_views.value())
            .flatten()
            .filter_map(|slot| slot.value()?.resolved_index())
    }
}

/// Display slots for a single master mode.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct DisplayViewGroup<'source> {
    /// Ordered view references with duplicate and explicit null slots intact.
    pub master_mode_views: AuthoredList<Box<SourceRecordReference<'source>>>,
}

impl<'source> DisplayViewGroup<'source> {
    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            master_mode_views: fields.record_link_array_to("MasterModeViews", VIEW, notes)?,
        })
    }
}

/// A display view, its protected name and the authored canvas choices.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct DisplayView<'source> {
    /// Source Record identity of the view.
    pub source: CanonicalRecordHeader<'source>,
    /// Canonical game-text reference for the view name.
    pub name: SourcedValue<GameTextRef>,
    /// Authored view category.
    pub view_type: SourcedValue<&'source str>,
    /// Original URL suffix, including an authored empty string.
    pub url_postfix: SourcedValue<&'source str>,
    /// Whether casts use the portrait orientation.
    pub casts_use_portrait: SourcedValue<bool>,
    /// Default landscape canvas.
    pub landscape_canvas: SourcedValue<Box<SourceRecordReference<'source>>>,
    /// Landscape replacements in authored order.
    pub landscape_canvas_style_override: AuthoredList<DisplayCanvasOverride<'source>>,
    /// Default portrait canvas.
    pub portrait_canvas: SourcedValue<Box<SourceRecordReference<'source>>>,
    /// Portrait replacements in authored order.
    pub portrait_canvas_style_override: AuthoredList<DisplayCanvasOverride<'source>>,
}

impl<'source> DisplayView<'source> {
    fn read(
        source: CanonicalRecordHeader<'source>,
        fields: Observed<'_, '_, '_, 'source>,
        projection: &CatalogProjection<'_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            source,
            name: fields.protected_locale("name", projection, notes)?,
            view_type: fields.borrowed_declared_enum("viewType", notes)?,
            url_postfix: fields.borrowed_string("urlpostfix", notes)?,
            casts_use_portrait: fields.boolean("castsUsePortrait", notes)?,
            landscape_canvas: fields.record_link_to("landscapeCanvas", CANVAS, notes)?,
            landscape_canvas_style_override: fields.class_array_to(
                "landscapeCanvasStyleOverride",
                OVERRIDE,
                notes,
                DisplayCanvasOverride::read,
            )?,
            portrait_canvas: fields.record_link_to("portraitCanvas", CANVAS, notes)?,
            portrait_canvas_style_override: fields.class_array_to(
                "portraitCanvasStyleOverride",
                OVERRIDE,
                notes,
                DisplayCanvasOverride::read,
            )?,
        })
    }
}

/// A manufacturer's style and the replacement canvas for a display view.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct DisplayCanvasOverride<'source> {
    /// Style that selects the override.
    pub manufacturer_style: SourcedValue<Box<SourceRecordReference<'source>>>,
    /// Canvas associated with the style.
    pub canvas: SourcedValue<Box<SourceRecordReference<'source>>>,
}

impl<'source> DisplayCanvasOverride<'source> {
    fn read(
        fields: Observed<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        Ok(Self {
            manufacturer_style: fields.record_link_to(
                "manufacturerStyle",
                "BuildingBlocks_Style",
                notes,
            )?,
            canvas: fields.record_link_to("canvas", CANVAS, notes)?,
        })
    }
}

pub(crate) struct DisplayViews;

impl Definition for DisplayViews {
    type Row<'source> = DisplayView<'source>;
    const SOURCE_TYPES: &'static [&'static str] = &[VIEW];
    const TEXT_OWNER: Option<TextOwner> = Some(TextOwner::DisplayViews);

    fn project<'source>(
        tree: &RecordTree<'source>,
        projection: &CatalogProjection<'_, 'source>,
        admission: &RecordObservation<'_, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<ScopedSourceRead<Self::Row<'source>>, CatalogError> {
        referenced_definition_read::read_selected(
            tree,
            projection.original(),
            admission,
            ConfigurationInspection::DisplayViews,
            cancel,
            |_, header, fields, notes| DisplayView::read(header, fields, projection, notes),
        )
    }
}
