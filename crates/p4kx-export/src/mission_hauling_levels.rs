// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::CatalogError;
use crate::catalog_read::original::OriginalFlowFields;
use crate::contract_hauling::{HaulingOrder, HaulingSource};
use crate::mission_facts::Levels;
use crate::mission_hauling::{
    HaulingLayer, HaulingProperty,
    origin::{Capture, Inputs},
};
use crate::mission_index::{Broker, Template};
use p4kx_extraction::StructValue;

/// The hauling orders of the levels of one contract entry, nearest level first.
pub(crate) struct HaulingLevels<'x, 'f> {
    /// The property levels with the source each one stands for.
    pub(crate) properties: [Option<(HaulingSource, &'x HaulingLayer<'f>)>; 4],
    /// The orders of the hauling objectives of the template.
    pub(crate) template_objective: Option<&'x HaulingProperty<'f>>,
    /// The orders of the hauling objectives of the broker entry.
    pub(crate) broker_objective: Option<&'x HaulingProperty<'f>>,
}

impl<'x, 'f> HaulingLevels<'x, 'f> {
    /// Returns the levels of a contract entry: the layers of its sub contract (when it is one),
    /// contract and handler, its template and its broker entry.
    pub(crate) fn of(
        levels: &Levels<'x, 'f>,
        template: Option<&'x Template<'f>>,
        broker: Option<&'x Broker<'f>>,
    ) -> Self {
        Self {
            properties: [
                levels
                    .sub
                    .map(|layer| (HaulingSource::SubContract, &layer.hauling)),
                Some((HaulingSource::Contract, &levels.contract.hauling)),
                Some((HaulingSource::Handler, &levels.handler.hauling)),
                template.map(|data| (HaulingSource::Template, &data.hauling)),
            ],
            template_objective: template.map(|data| &data.objective_orders),
            broker_objective: broker.map(|data| &data.objective_orders),
        }
    }

    /// Keeps every hauling declaration on the nearest declaring level, then the objective orders.
    pub(crate) fn orders(
        &self,
        fields: &OriginalFlowFields<'_, '_, 'f>,
        contract: &StructValue<'f>,
    ) -> Result<Vec<HaulingOrder<'f>>, CatalogError> {
        let capture = Capture(Some(fields));
        let mut orders = Vec::new();
        for (index, current) in self.properties.iter().enumerate() {
            let Some((source, level)) = current else {
                continue;
            };
            for property in &level.orders {
                let nearer = self.properties.iter().take(index).flatten();
                if property
                    .name
                    .is_some_and(|name| nearer.clone().any(|(_, layer)| layer.declares(name)))
                {
                    continue;
                }
                let mut inputs = Inputs::default();
                if property.name.is_some() {
                    for (_, layer) in nearer {
                        inputs.include(&layer.declarations);
                    }
                }
                if *source == HaulingSource::Template {
                    inputs.include(&capture.selector(contract, "template")?);
                }
                orders.push(property.project(*source, inputs, fields)?);
            }
        }
        if let Some(order) = self.objective(fields, contract)? {
            orders.push(order);
        }
        Ok(orders)
    }

    fn objective(
        &self,
        fields: &OriginalFlowFields<'_, '_, 'f>,
        contract: &StructValue<'f>,
    ) -> Result<Option<HaulingOrder<'f>>, CatalogError> {
        let capture = Capture(Some(fields));
        if let Some(template) = self
            .template_objective
            .filter(|order| !order.requirements.is_empty())
        {
            let inputs = capture.selector(contract, "template")?;
            return template
                .project(HaulingSource::TemplateObjective, inputs, fields)
                .map(Some);
        }
        let Some(broker) = self
            .broker_objective
            .filter(|order| !order.requirements.is_empty())
        else {
            return Ok(None);
        };
        let mut inputs = capture.selector(contract, "missionBrokerEntry")?;
        inputs.include(&capture.selector(contract, "template")?);
        if let Some(template) = self.template_objective {
            inputs.include(&template.evidence.selection);
            inputs.include(&template.membership);
        }
        broker
            .project(HaulingSource::BrokerObjective, inputs, fields)
            .map(Some)
    }
}

impl<'f> HaulingProperty<'f> {
    fn project(
        &self,
        source: HaulingSource,
        selection: Inputs,
        fields: &OriginalFlowFields<'_, '_, 'f>,
    ) -> Result<HaulingOrder<'f>, CatalogError> {
        Ok(HaulingOrder {
            source,
            variable_name: self.name,
            requirements: self.requirements.clone(),
            field_origins: self
                .evidence
                .finish(fields.sources(), selection, &self.membership)?,
        })
    }
}
