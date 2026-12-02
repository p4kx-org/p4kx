// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Reference, StructValue, Value as Original, ValueError};
use serde::Deserialize;
use serde_json::Value;

use crate::real_archive_item_components::cell;
use crate::real_archive_item_durability::rows;

use super::TestResult;
use super::original_arena::{equivalent, present, state, verify_members};

#[derive(Clone, Copy)]
pub(super) struct Fields(pub(super) Option<bool>);

impl Fields {
    pub(super) fn owned(
        self,
        original: Option<&Original<'_>>,
        carrier: &Value,
        compare: impl FnOnce(&StructValue<'_>, &Value) -> TestResult,
    ) -> TestResult {
        self.value(original, carrier, |raw, output| {
            let Original::Struct(source) = raw else {
                return Err("original interaction unit is not a struct".into());
            };
            equivalent(cell(output, "sourceType")?, source.type_name(), self.0)?;
            compare(source, output)
        })
    }

    pub(super) fn units(
        self,
        original: Option<&Original<'_>>,
        carrier: &Value,
        mut compare: impl FnMut(&StructValue<'_>, &Value) -> TestResult,
    ) -> TestResult {
        self.array(original, carrier, |raw, output| {
            self.owned(Some(raw), output, &mut compare)
        })
    }

    pub(super) fn links(
        self,
        original: Option<&Original<'_>>,
        carrier: &Value,
        target: Target,
    ) -> TestResult<usize> {
        let mut instances = 0;
        self.array(original, carrier, |raw, output| {
            instances += self.link(Some(raw), output, target)?;
            Ok(())
        })?;
        Ok(instances)
    }

    pub(super) fn link(
        self,
        original: Option<&Original<'_>>,
        carrier: &Value,
        target: Target,
    ) -> TestResult<usize> {
        if let (Some(Original::Error(error)), Target::Record) = (original, target) {
            let (guid, status) = match error {
                ValueError::DanglingReference { guid } => (guid, "dangling"),
                ValueError::UnexpectedReferenceType { guid, .. } => (guid, "unexpectedTargetType"),
                _ => return state(carrier, "unreadable").map(|()| 0),
            };
            let output = present(carrier, self.0)?;
            if output["status"] != status {
                return Err("unresolved original interaction target status differs".into());
            }
            equivalent(cell(output, "guid")?, guid.to_string(), self.0)?;
            for field in ["targetRecordIndex", "recordPath", "targetType"] {
                state(cell(output, field)?, "absent")?;
            }
            return Ok(0);
        }
        let mut instances = 0;
        self.value(original, carrier, |raw, output| {
            let Original::Reference(original) = raw else {
                return Err("invalid original interaction reference".into());
            };
            instances = self.reference(original, output, target)?;
            Ok(())
        })?;
        Ok(instances)
    }

    fn reference(self, raw: &Reference<'_>, output: &Value, target: Target) -> TestResult<usize> {
        equivalent(
            cell(output, "targetRecordIndex")?,
            raw.record_index(),
            self.0,
        )?;
        equivalent(cell(output, "recordPath")?, raw.record_path(), self.0)?;
        match target {
            Target::Record => {
                equivalent(cell(output, "guid")?, raw.guid().to_string(), self.0)?;
                equivalent(cell(output, "targetType")?, raw.type_name(), self.0)?;
                if output["status"] != "present" {
                    return Err("original interaction Record target status differs".into());
                }
                Ok(0)
            }
            Target::Weak => {
                equivalent(cell(output, "recordGuid")?, raw.guid().to_string(), self.0)?;
                let target = cell(output, "target")?;
                equivalent(cell(target, "sourceType")?, raw.type_name(), self.0)?;
                if let Some(location) = raw.location() {
                    if target["type"] != "instance" {
                        return Err("original interaction instance target kind differs".into());
                    }
                    equivalent(cell(target, "location")?, location.to_string(), self.0)?;
                    Ok(1)
                } else if target["type"] == "record" {
                    Ok(0)
                } else {
                    Err("original interaction Record target kind differs".into())
                }
            }
        }
    }

    pub(super) fn locale_reference(
        self,
        original: Option<&Original<'_>>,
        carrier: &Value,
    ) -> TestResult {
        self.value(original, carrier, |raw, output| {
            if matches!(raw, Original::Locale(_))
                && output.as_str().is_some_and(|id| !id.is_empty())
            {
                return Ok(());
            }
            Err("original interaction locale reference differs".into())
        })
    }

    pub(super) fn scalar(self, original: Option<&Original<'_>>, carrier: &Value) -> TestResult {
        self.value(original, carrier, |raw, output| {
            let expected = match raw {
                Original::Bool(value) => Value::from(*value),
                Original::String(value) | Original::Enum(value) => Value::from(*value),

                Original::Single(value) => {
                    let bits = format!("{:08x}", value.to_bits());
                    let finite = Option::<f32>::deserialize(cell(output, "finite")?)?;
                    if output["rawBits"] == bits
                        && finite.map(f32::to_bits) == value.is_finite().then_some(value.to_bits())
                    {
                        return Ok(());
                    }
                    return Err("original interaction Single bits or finite value differ".into());
                }
                _ => return Err("unexpected original interaction scalar type".into()),
            };
            if output != &expected {
                return Err("original interaction scalar differs".into());
            }
            Ok(())
        })
    }

    pub(super) fn members(
        self,
        original: &StructValue<'_>,
        row: &Value,
        projected: &[(&str, &str)],
    ) -> TestResult<usize> {
        let mut consumed = Vec::new();
        for (original, projected) in projected {
            if matches!(
                cell(row, projected)?["state"].as_str(),
                Some("present" | "null")
            ) {
                consumed.push(*original);
            }
        }
        verify_members(original, row, &consumed, self.0)
    }

    fn array(
        self,
        original: Option<&Original<'_>>,
        carrier: &Value,
        mut compare: impl FnMut(&Original<'_>, &Value) -> TestResult,
    ) -> TestResult {
        self.value(original, carrier, |raw, output| {
            let Original::Array(original) = raw else {
                return Err("original interaction unit list is not an array".into());
            };
            let output = rows(output, "")?;
            if output.len() != original.len() {
                return Err("interaction list lost physical occurrences".into());
            }
            for (raw, output) in original.iter().zip(output) {
                compare(raw, output)?;
            }
            Ok(())
        })
    }

    fn value(
        self,
        original: Option<&Original<'_>>,
        carrier: &Value,
        compare: impl FnOnce(&Original<'_>, &Value) -> TestResult,
    ) -> TestResult {
        match original {
            None => state(carrier, "absent"),
            Some(Original::Null) => state(carrier, "null"),
            Some(Original::Error(_)) => state(carrier, "unreadable"),
            Some(original) => compare(original, present(carrier, self.0)?),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Target {
    Record,
    Weak,
}
