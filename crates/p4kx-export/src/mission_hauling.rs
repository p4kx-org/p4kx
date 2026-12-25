// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::StructValue;

use crate::CatalogError;
use crate::contract_hauling::HaulingRequirement;
use crate::record_fields::{structs, structure, text};

#[path = "mission_hauling_origin.rs"]
pub(crate) mod origin;
#[path = "mission_hauling_requirements.rs"]
mod requirements;

use origin::{Capture, Evidence, Inputs};

const ORDERS_PROPERTY: &str = "MissionPropertyValue_HaulingOrders";
const HAULING_HANDLER: &str = "ObjectiveHandler_Hauling";

/// A property or objective order with its own original inputs.
#[derive(Debug, Default)]
pub(crate) struct HaulingProperty<'f> {
    pub(crate) name: Option<&'f str>,
    pub(crate) requirements: Vec<HaulingRequirement>,
    pub(crate) evidence: Evidence,
    pub(crate) membership: Inputs,
}

/// The hauling declarations and other named overrides of a single property array.
#[derive(Debug, Default)]
pub(crate) struct HaulingLayer<'f> {
    pub(crate) orders: Vec<HaulingProperty<'f>>,
    pub(crate) declarations: Inputs,
    other_names: Vec<&'f str>,
}

impl HaulingLayer<'_> {
    pub(crate) fn declares(&self, name: &str) -> bool {
        self.other_names.contains(&name) || self.orders.iter().any(|order| order.name == Some(name))
    }
}

/// Retains each hauling slot and names that shadow orders of an outer level.
pub(crate) fn property_orders<'f>(
    parent: Option<&StructValue<'f>>,
    name: &str,
    capture: Capture<'_, '_, '_, 'f>,
    mut selected: Inputs,
) -> Result<HaulingLayer<'f>, CatalogError> {
    if let Some(parent) = parent {
        selected.include(&capture.selector(parent, name)?);
    }
    let mut layer = HaulingLayer {
        declarations: selected.clone(),
        ..HaulingLayer::default()
    };
    for property in structs(parent, name) {
        let variable = text(Some(property), "missionVariableName");
        let selector = capture.selector(property, "missionVariableName")?;
        layer.declarations.include(&selector);
        if let Some(value) = structure(Some(property), "value")
            && value.type_name() == ORDERS_PROPERTY
        {
            let mut order = property_contents(value, capture)?;
            order.name = variable;
            order.evidence.selection = selected.clone();
            order.evidence.selection.include(&capture.kind(property)?);
            order
                .evidence
                .selection
                .include(&capture.selector(property, "value")?);
            order.evidence.selection.include(&capture.kind(value)?);
            order.evidence.selection.include(&selector);
            if capture.collects_evidence() {
                order.evidence.add("/source", Inputs::default())?;
                order.evidence.add(
                    "/variableName",
                    capture.payload(property, "missionVariableName")?,
                )?;
            }
            layer.orders.push(order);
        } else if let Some(variable) = variable {
            layer.other_names.push(variable);
        }
    }
    Ok(layer)
}

/// Reads the requirements a `MissionPropertyValue_HaulingOrders` value states.
pub(crate) fn value_requirements(
    value: &StructValue<'_>,
) -> Result<Vec<HaulingRequirement>, CatalogError> {
    Ok(property_contents(value, Capture(None))?.requirements)
}

fn property_contents<'f>(
    value: &StructValue<'f>,
    capture: Capture<'_, '_, '_, 'f>,
) -> Result<HaulingProperty<'f>, CatalogError> {
    let branch = capture.selector(value, "haulingOrderContent")?;
    let mut order = HaulingProperty::default();
    let mut membership = branch.clone();
    for content in structs(Some(value), "haulingOrderContent") {
        requirements::append(
            &mut order,
            content,
            false,
            capture,
            &branch,
            &mut membership,
        )?;
    }
    order.membership = membership;
    Ok(order)
}

/// Reads explicit objective orders and the selection used for broker fallback.
pub(crate) fn objective_orders<'f>(
    root: &StructValue<'f>,
    capture: Capture<'_, '_, '_, 'f>,
) -> Result<HaulingProperty<'f>, CatalogError> {
    let mut order = HaulingProperty::default();
    order.evidence.selection = capture.selector(root, "objectiveTokens")?;
    let mut membership = Inputs::default();
    for token in structs(Some(root), "objectiveTokens") {
        let mut branch = capture.selector(token, "objectiveHandler")?;
        let Some(handler) = structure(Some(token), "objectiveHandler") else {
            membership.include(&branch);
            continue;
        };
        branch.include(&capture.kind(handler)?);
        if handler.type_name() == HAULING_HANDLER {
            branch.include(&capture.selector(handler, "haulingOrders")?);
            for content in structs(Some(handler), "haulingOrders") {
                requirements::append(&mut order, content, true, capture, &branch, &mut membership)?;
            }
        }
        membership.include(&branch);
    }
    order.membership = membership;
    if capture.collects_evidence() {
        order.evidence.add("/source", order.membership.clone())?;
        order
            .evidence
            .add("/variableName", order.membership.clone())?;
    }
    Ok(order)
}
