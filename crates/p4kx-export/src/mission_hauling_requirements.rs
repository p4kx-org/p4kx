// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{StructValue, Value};
use serde_json::Number;

use super::HaulingProperty;
use super::origin::{Capture, Inputs};
use crate::CatalogError;
use crate::contract_hauling::{HaulingItem, HaulingItemKind, HaulingRequirement};
use crate::record_fields;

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
    let path = capture
        .collects_evidence()
        .then(|| format!("/requirements/{}", order.requirements.len()));
    let options = if content.type_name() == "HaulingOrderContent_Or" {
        capture.options(order, content, objective, &mut selected, path.as_deref())?
    } else if let Some(kind) = item_kind(content, objective) {
        let item = capture.item(
            order,
            path.as_ref()
                .map(|path| format!("{path}/options/0/0"))
                .as_deref(),
            content,
            kind,
            &selected,
        )?;
        if let Some(path) = &path {
            order
                .evidence
                .add(&format!("{path}/options/0"), selected.clone())?;
        }
        vec![vec![item]]
    } else {
        return Ok(());
    };
    if let Some(path) = path {
        order.evidence.add(&path, selected.clone())?;
        order.evidence.add(&format!("{path}/options"), selected)?;
    }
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

fn scu_value(value: &Value<'_>) -> Option<Number> {
    match *value {
        Value::Single(value) => Number::from_f64(f64::from(value)),
        Value::Double(value) => Number::from_f64(value),
        Value::UInt64(value) => Some(Number::from(value)),
        _ => record_fields::integer_value(value).map(Number::from),
    }
}

impl<'f> Capture<'_, '_, '_, 'f> {
    fn options(
        self,
        order: &mut HaulingProperty<'f>,
        content: &StructValue<'f>,
        objective: bool,
        selected: &mut Inputs,
        path: Option<&str>,
    ) -> Result<Vec<Vec<HaulingItem>>, CatalogError> {
        selected.include(&self.selector(content, "options")?);
        let mut options = Vec::new();
        let mut members = selected.clone();
        for option in record_fields::structs(Some(content), "options") {
            let mut inputs = selected.clone();
            inputs.include(&self.kind(option)?);
            inputs.include(&self.selector(option, "orders")?);
            let option_path = path.map(|path| format!("{path}/options/{}", options.len()));
            let mut items = Vec::new();
            let mut item_members = inputs.clone();
            for raw in record_fields::structs(Some(option), "orders") {
                let kind = self.kind(raw)?;
                item_members.include(&kind);
                if let Some(item_kind) = item_kind(raw, objective) {
                    let mut local = inputs.clone();
                    local.include(&kind);
                    items.push(
                        self.item(
                            order,
                            option_path
                                .as_ref()
                                .map(|path| format!("{path}/{}", items.len()))
                                .as_deref(),
                            raw,
                            item_kind,
                            &local,
                        )?,
                    );
                }
            }
            members.include(&item_members);
            if let Some(path) = option_path {
                order.evidence.add(&path, item_members)?;
            }
            options.push(items);
        }
        *selected = members;
        Ok(options)
    }

    fn item(
        self,
        order: &mut HaulingProperty<'f>,
        path: Option<&str>,
        raw: &StructValue<'f>,
        kind: HaulingItemKind,
        selected: &Inputs,
    ) -> Result<HaulingItem, CatalogError> {
        if let Some(path) = path {
            order.evidence.add(path, selected.clone())?;
            order
                .evidence
                .add(&format!("{path}/kind"), selected.clone())?;
        }
        let mut value = |column: &str, name: &str, enabled: bool| -> Result<_, CatalogError> {
            if let Some(path) = path {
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
            resource_guid: value("resourceGuid", "resource", true)?
                .and_then(record_fields::record_reference),
            entity_class_guid: value("entityClassGuid", "entityClass", true)?
                .and_then(record_fields::record_reference),
            entity_classes_guid: value("entityClassesGuid", "haulingEntityClasses", true)?
                .and_then(record_fields::record_reference),
            min_scu: value("minScu", "minSCU", true)?.and_then(scu_value),
            max_scu: value("maxScu", "maxSCU", true)?.and_then(scu_value),
            max_container_size: value("maxContainerSize", "maxContainerSize", true)?
                .and_then(scu_value),
            min_amount: value("minAmount", "minAmount", pieces)?
                .and_then(record_fields::integer_value),
            max_amount: value("maxAmount", "maxAmount", pieces)?
                .and_then(record_fields::integer_value),
        })
    }
}

#[cfg(test)]
mod tests {
    use p4kx_extraction::Value;
    use serde_json::Number;

    use super::scu_value;

    #[test]
    fn scu_keeps_exact_integers_and_finite_fractions() {
        assert_eq!(
            scu_value(&Value::Int64(i64::MIN)),
            Some(Number::from(i64::MIN)),
            "signed integer precision"
        );
        assert_eq!(
            scu_value(&Value::UInt64(u64::MAX)),
            Some(Number::from(u64::MAX)),
            "unsigned integer precision"
        );
        assert_eq!(
            scu_value(&Value::Double(4.0625)),
            Number::from_f64(4.0625),
            "fractional SCU precision"
        );
    }

    #[test]
    fn scu_omits_non_finite_values() {
        assert_eq!(scu_value(&Value::Single(f32::NAN)), None, "NaN");
        assert_eq!(
            scu_value(&Value::Single(f32::INFINITY)),
            None,
            "positive infinity"
        );
        assert_eq!(
            scu_value(&Value::Double(f64::NEG_INFINITY)),
            None,
            "negative infinity"
        );
    }
}
