// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use super::PhysicalComponents;
use crate::CatalogError;
use crate::catalog_table::CatalogTable;
use crate::catalog_v3::catalog_entity_component_read::{
    self as entity_component, ComponentKind, ComponentRead, ComponentSelection,
};

impl<'source> PhysicalComponents<'_, '_, 'source> {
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
