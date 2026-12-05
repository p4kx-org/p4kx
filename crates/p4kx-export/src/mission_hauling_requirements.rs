// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::StructValue;

use super::HaulingProperty;
use super::origin::{Capture, Inputs};
use crate::CatalogError;
use crate::contract_hauling::{HaulingItem, HaulingItemKind, HaulingRequirement};
use crate::record_fields::{integer_value, record_reference, structs};

/// Assigns output indices only to retained requirements and items.
pub(super) fn append<'f>(
    order: &mut HaulingProperty<'f>,
    content: &StructValue<'f>,
    objective: bool,
    capture: Capture<'_, '_, '_, 'f>,
    branch: &Inputs,
    membership: &mut Inputs,
) -> Result<(), CatalogError> {
    let kind = capture.kind(content)?;
    membership.include(&kind);
    let mut selected = branch.clone();
    selected.include(&kind);
    let path = format!("/requirements/{}", order.requirements.len());
    let options = if content.type_name() == "HaulingOrderContent_Or" {
        selected.include(&capture.selector(content, "options")?);
        let mut options = Vec::new();
        let mut members = selected.clone();
        for option in structs(Some(content), "options") {
            let mut inputs = selected.clone();
            inputs.include(&capture.kind(option)?);
            inputs.include(&capture.selector(option, "orders")?);
            let option_path = format!("{path}/options/{}", options.len());
            let mut items = Vec::new();
            let mut item_members = inputs.clone();
            for raw in structs(Some(option), "orders") {
                let kind = capture.kind(raw)?;
                item_members.include(&kind);
                if let Some(item_kind) = item_kind(raw, objective) {
                    let mut local = inputs.clone();
                    local.include(&kind);
                    items.push(capture.item(
                        order,
                        &format!("{option_path}/{}", items.len()),
                        raw,
                        item_kind,
                        &local,
                    )?);
                }
            }
            members.include(&item_members);
            order.evidence.add(&option_path, item_members)?;
            options.push(items);
        }
        selected = members;
        options
    } else if let Some(kind) = item_kind(content, objective) {
        let item = capture.item(
            order,
            &format!("{path}/options/0/0"),
            content,
            kind,
            &selected,
        )?;
        order
            .evidence
            .add(&format!("{path}/options/0"), selected.clone())?;
        vec![vec![item]]
    } else {
        return Ok(());
    };
    order.evidence.add(&path, selected.clone())?;
    order.evidence.add(&format!("{path}/options"), selected)?;
    order.requirements.push(HaulingRequirement { options });
    Ok(())
}

fn item_kind(order: &StructValue<'_>, objective: bool) -> Option<HaulingItemKind> {
    let (_, suffix) = order.type_name().split_once('_')?;
    match suffix {
        "Resource" | "ResourceUnlimitedDropOff" => Some(HaulingItemKind::Resource),
        "EntityClass" => Some(HaulingItemKind::EntityClass),
        "EntityClasses" => Some(HaulingItemKind::EntityClasses),
        "MissionItem" if !objective => Some(HaulingItemKind::MissionItem),
        _ => None,
    }
}

impl<'f> Capture<'_, '_, '_, 'f> {
    fn item(
        self,
        order: &mut HaulingProperty<'f>,
        path: &str,
        raw: &StructValue<'f>,
        kind: HaulingItemKind,
        selected: &Inputs,
    ) -> Result<HaulingItem, CatalogError> {
        if self.0.is_some() {
            order.evidence.add(path, selected.clone())?;
            order
                .evidence
                .add(&format!("{path}/kind"), selected.clone())?;
        }
        let mut value = |column: &str, name: &str, enabled: bool| -> Result<_, CatalogError> {
            if self.0.is_some() {
                let mut inputs = selected.clone();
                if enabled {
                    inputs.include(&self.payload(raw, name)?);
                }
                order.evidence.add(&format!("{path}/{column}"), inputs)?;
            }
            Ok(if enabled { raw.field(name) } else { None })
        };
        let pieces = kind != HaulingItemKind::Resource;
        Ok(HaulingItem {
            kind,
            resource_guid: value("resourceGuid", "resource", true)?.and_then(record_reference),
            entity_class_guid: value("entityClassGuid", "entityClass", true)?
                .and_then(record_reference),
            entity_classes_guid: value("entityClassesGuid", "haulingEntityClasses", true)?
                .and_then(record_reference),
            min_scu: value("minScu", "minSCU", true)?.and_then(integer_value),
            max_scu: value("maxScu", "maxSCU", true)?.and_then(integer_value),
            max_container_size: value("maxContainerSize", "maxContainerSize", true)?
                .and_then(integer_value),
            min_amount: value("minAmount", "minAmount", pieces)?.and_then(integer_value),
            max_amount: value("maxAmount", "maxAmount", pieces)?.and_then(integer_value),
        })
    }
}
