// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::catalog_v3::referenced_definition_read::{self, Selection};
use crate::export_field_inspection::ConfigurationInspection;
use std::collections::{BTreeSet, HashSet};

use p4kx_extraction::DataForge;

use super::PhysicalComponents;
use crate::canonical_record_header::CanonicalRecordHeader;
use crate::catalog_number_capture::CapturedNumber;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_table::CatalogTable;
use crate::catalog_v3::authored_fields::Observed;
use crate::catalog_v3::catalog_entity_component_read::{
    self as entity_component, ComponentKind, ComponentRead, ComponentSelection,
};
use crate::catalog_v3::interaction_conditions::presets::{self, InteractionConditionPreset};
use crate::catalog_v3::location_inventory_definition::{self, LocationInventory};
use crate::collected::Collected;
use crate::source_fields::FieldError;
use crate::{CatalogError, CatalogOptions};

impl<'options, 'input, 'source> PhysicalComponents<'options, 'input, 'source> {
    pub(super) const fn new(
        forge: &'source DataForge<'source>,
        projection: &'options CatalogProjection<'input, 'source>,
        options: &'options CatalogOptions<'input>,
        collected: &'options mut Collected<'source>,
        numbers: &'options mut Vec<CapturedNumber>,
    ) -> Self {
        Self {
            forge,
            projection,
            options,
            collected,
            numbers,
        }
    }

    pub(super) fn location_inventories(
        &mut self,
    ) -> Result<CatalogTable<LocationInventory<'source>>, CatalogError> {
        let mut table = self.definition_table(
            location_inventory_definition::SOURCE_TYPE,
            ConfigurationInspection::LocationInventory,
            LocationInventory::project,
        )?;
        table.rows.sort_by_cached_key(|row| {
            let header = row.header();
            (
                header.guid.value().map(|guid| guid.text()),
                header.record_index().value().copied(),
            )
        });
        Ok(table)
    }

    pub(super) fn interaction_condition_presets(
        &mut self,
    ) -> Result<CatalogTable<InteractionConditionPreset<'source>>, CatalogError> {
        let linked = std::mem::take(&mut self.collected.interaction_presets);
        self.linked_definition_table(
            presets::SOURCE_TYPE,
            ConfigurationInspection::InteractionConditionPreset,
            &linked,
            InteractionConditionPreset::read,
        )
    }

    pub(super) fn definition_table<Row>(
        &mut self,
        source_type: &str,
        inspection: ConfigurationInspection,
        project: referenced_definition_read::Projection<'source, Row>,
    ) -> Result<CatalogTable<Row>, CatalogError> {
        self.linked_definition_table(source_type, inspection, &BTreeSet::new(), project)
    }

    pub(super) fn linked_definition_table<Row>(
        &mut self,
        source_type: &str,
        inspection: ConfigurationInspection,
        linked: &BTreeSet<u32>,
        project: impl Fn(
            &'source str,
            CanonicalRecordHeader<'source>,
            Observed<'_, '_, '_, 'source>,
            &mut Vec<FieldError>,
        ) -> Result<Row, CatalogError>,
    ) -> Result<CatalogTable<Row>, CatalogError> {
        let source_types = &[source_type];
        let definitions = referenced_definition_read::read(
            self.forge,
            self.projection.original(),
            &Selection {
                source_types,
                linked,
                filter: self.options.filter,
                inspection,
            },
            self.options.cancel,
            project,
        )?;
        let rows = self.keep_definitions(definitions);
        Ok(CatalogTable::new(self.forge, source_types, rows))
    }

    pub(super) fn table<Row>(
        &mut self,
        component: ComponentKind,
        project: entity_component::Projection<'source, Row>,
    ) -> Result<CatalogTable<Row>, CatalogError> {
        self.selected_table(component, project, None)
    }

    pub(super) fn selected_table<Row>(
        &mut self,
        component: ComponentKind,
        project: entity_component::Projection<'source, Row>,
        dependencies: Option<&HashSet<u32>>,
    ) -> Result<CatalogTable<Row>, CatalogError> {
        let ComponentRead {
            rows,
            numbers,
            ledger,
            failures,
        } = entity_component::read(
            self.forge,
            self.projection.original(),
            &ComponentSelection::export(self.options.filter, dependencies),
            self.options.cancel,
            &component,
            project,
        )?;
        self.collected.ledger.merge(ledger);
        self.collected.add_failures(failures);
        self.numbers.extend(numbers);
        Ok(CatalogTable::new(
            self.forge,
            &[component.source_type],
            rows,
        ))
    }
}
