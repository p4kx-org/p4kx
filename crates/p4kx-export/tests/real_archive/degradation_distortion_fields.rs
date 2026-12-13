// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{SourceValueState, StructValue, Value as Original};
use serde::Deserialize as _;
use serde_json::Value;

use crate::catalog_v3_consumer::source_values::marker_source_value;
use crate::real_archive_item_components::cell;

use super::TestResult;

#[derive(Clone, Copy)]
pub(super) enum Shape {
    Boolean,
    Single,
    Text,
    Enumeration,
    Object(&'static [&'static str]),
    Array,
}

impl Shape {
    fn accepts(self, original: &Original<'_>) -> bool {
        match (self, original) {
            (Self::Boolean, Original::Bool(_))
            | (Self::Single, Original::Single(_))
            | (Self::Text, Original::String(_))
            | (Self::Enumeration, Original::Enum(_))
            | (Self::Array, Original::Array(_)) => true,
            (Self::Object(types), Original::Struct(unit)) => types.contains(&unit.type_name()),
            _ => false,
        }
    }
}

pub(super) type Mapping = (&'static str, &'static str, Shape);

pub(super) struct Fields {
    encrypted: Option<bool>,
    pub(super) states: BTreeMap<SourceValueState, usize>,
    pub(super) components: usize,
    pub(super) accumulators: usize,
    pub(super) curve_points: usize,
}

impl Fields {
    pub(super) const fn new(encrypted: Option<bool>) -> Self {
        Self {
            encrypted,
            states: BTreeMap::new(),
            components: 0,
            accumulators: 0,
            curve_points: 0,
        }
    }

    pub(super) fn expected(&mut self, carrier: &Value, expected: impl Into<Value>) -> TestResult {
        let output = self.payload(carrier, SourceValueState::Present)?;
        if output != Some(&expected.into()) {
            return Err("physical degradation or distortion owner/slot differs".into());
        }
        Ok(())
    }

    pub(super) fn members(
        &mut self,
        original: &StructValue<'_>,
        output: &Value,
        mappings: &[Mapping],
        nested: &[&str],
    ) -> TestResult {
        self.selected_members(original, output, mappings)?;
        declarations(original, &[mappings], nested)
    }

    pub(super) fn selected_members(
        &mut self,
        original: &StructValue<'_>,
        output: &Value,
        mappings: &[Mapping],
    ) -> TestResult {
        for (source, target, shape) in mappings {
            self.scalar(original.field(source), cell(output, target)?, *shape)
                .map_err(|error| format!("condition source member {source}: {error}"))?;
        }
        Ok(())
    }

    pub(super) fn owned(
        &mut self,
        original: Option<&Original<'_>>,
        output: &Value,
        types: &'static [&'static str],
        compare: impl FnOnce(&mut Self, &StructValue<'_>, &Value) -> TestResult,
    ) -> TestResult {
        if let Some(value) = self.value(original, output, Shape::Object(types))? {
            let Some(Original::Struct(unit)) = original else {
                return Err("present condition object lacks its original struct".into());
            };
            compare(self, unit, value)?;
        }
        Ok(())
    }

    pub(super) fn array(
        &mut self,
        original: Option<&Original<'_>>,
        output: &Value,
        mut compare: impl FnMut(&mut Self, &Original<'_>, &Value) -> TestResult,
    ) -> TestResult {
        if let Some(value) = self.value(original, output, Shape::Array)? {
            let Some(Original::Array(original)) = original else {
                return Err("present condition list lacks its original array".into());
            };
            let observed = value.as_array().ok_or("condition array payload")?;
            if original.len() != observed.len() {
                return Err("condition list lost or repeated physical slots".into());
            }
            for (original, observed) in original.iter().zip(observed) {
                compare(self, original, observed)?;
            }
        }
        Ok(())
    }

    fn scalar(
        &mut self,
        original: Option<&Original<'_>>,
        carrier: &Value,
        shape: Shape,
    ) -> TestResult {
        let Some(value) = self.value(original, carrier, shape)? else {
            return Ok(());
        };
        let equal = match original {
            Some(Original::Bool(original)) => value.as_bool() == Some(*original),
            Some(Original::String(original) | Original::Enum(original)) => {
                value.as_str() == Some(*original)
            }
            Some(Original::Single(original)) => {
                let finite = Option::<f32>::deserialize(cell(value, "finite")?)?;
                value["rawBits"] == format!("{:08x}", original.to_bits())
                    && finite.map(f32::to_bits)
                        == original.is_finite().then_some(original.to_bits())
            }
            _ => false,
        };
        if !equal {
            return Err("condition scalar differs from its original storage".into());
        }
        Ok(())
    }

    fn value<'wire>(
        &mut self,
        original: Option<&Original<'_>>,
        output: &'wire Value,
        shape: Shape,
    ) -> TestResult<Option<&'wire Value>> {
        let state = match original {
            None => SourceValueState::Absent,
            Some(Original::Null) => SourceValueState::Null,
            Some(Original::Error(_)) => SourceValueState::Unreadable,
            Some(original) if shape.accepts(original) => SourceValueState::Present,
            Some(Original::Struct(_)) if matches!(shape, Shape::Object(_)) => {
                SourceValueState::Unsupported
            }
            Some(_) => SourceValueState::Invalid,
        };
        self.payload(output, state)
    }

    fn payload<'wire>(
        &mut self,
        carrier: &'wire Value,
        expected: SourceValueState,
    ) -> TestResult<Option<&'wire Value>> {
        let output = marker_source_value(carrier)?;
        let state = SourceValueState::deserialize(cell(carrier, "state")?)?;
        if state != expected {
            return Err("condition source read state differs".into());
        }
        let marker = if state == SourceValueState::Unreadable && self.encrypted == Some(false) {
            None
        } else {
            self.encrypted
        };
        if carrier.get("containsEncryptedSource") != Some(&Value::from(marker)) {
            return Err("condition field encryption origin differs".into());
        }
        *self.states.entry(state).or_default() += 1;
        Ok(output)
    }
}

pub(super) fn declarations(
    original: &StructValue<'_>,
    mappings: &[&[Mapping]],
    nested: &[&str],
) -> TestResult {
    if original.fields().iter().any(|field| {
        !nested.contains(&field.name())
            && !mappings
                .iter()
                .any(|group| group.iter().any(|(source, _, _)| *source == field.name()))
    }) {
        return Err("condition source declares an unreviewed original member".into());
    }
    Ok(())
}
