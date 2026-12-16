// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective reads of physical dashboard display links.

use p4kx_extraction::{Archive, CancelToken, DataForgeEntry};

use super::EquipmentSnapshot;
use super::component_query::equipment_component_query;
use crate::CatalogError;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use crate::catalog_v3::catalog_independent_configurations::cockpit_displays::SeatDashboards;

pub use crate::catalog_v3::catalog_independent_configurations::cockpit_displays::{
    DashboardDisplays, SeatDashboard,
};

equipment_component_query!(
    SeatDashboards,
    SeatDashboard,
    SeatDashboardSnapshot,
    with_seat_dashboards,
    with_seat_dashboards_from
);
