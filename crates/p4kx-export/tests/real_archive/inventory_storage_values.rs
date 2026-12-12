// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{StructValue, Value as Original, ValueError};
use serde_json::{Value, json};

use crate::catalog_v3_consumer::source_values;
use crate::real_archive_inventory_interactions::original_arena;

use super::TestResult;

#[derive(Clone, Copy)]
pub(super) struct Check {
    encrypted: Option<bool>,
}

impl Check {
    pub(super) const fn new(encrypted: Option<bool>) -> Self {
        Self { encrypted }
    }

    pub(super) fn present(self, cell: &Value) -> TestResult<&Value> {
        let value =
            source_values::marker_source_value(cell)?.ok_or("present original inventory value")?;
        if self.encrypted == Some(true) {
            require(
                field(cell, "containsEncryptedSource")? == &Value::Bool(true),
                "encrypted original inventory value lost its marker",
            )?;
        }
        Ok(value)
    }

    pub(super) fn leaf(self, cell: &Value, expected: &Value) -> TestResult {
        require(
            field(cell, "containsEncryptedSource")? == &json!(self.encrypted),
            "inventory source encryption marker differs",
        )?;
        require(
            self.present(cell)? == expected,
            "original inventory scalar differs",
        )
    }

    pub(super) fn scalar(self, original: Option<&Original<'_>>, cell: &Value) -> TestResult {
        let expected = match original {
            Some(Original::Bool(value)) => json!(value),
            Some(Original::Int32(value)) => json!(value),
            Some(Original::String(value) | Original::Enum(value)) => json!(value),
            Some(Original::Single(value)) => {
                require(
                    field(cell, "containsEncryptedSource")? == &json!(self.encrypted),
                    "inventory source encryption marker differs",
                )?;
                let number = self.present(cell)?;
                require(
                    field(number, "rawBits")? == &json!(format!("{:08x}", value.to_bits())),
                    "original inventory Single bits differ",
                )?;
                let finite = if value.is_finite() {
                    json!(value)
                } else {
                    Value::Null
                };
                return require(
                    field(number, "finite")? == &finite,
                    "inventory finite Single projection differs",
                );
            }
            _ => return Self::state(original, cell),
        };
        self.leaf(cell, &expected)
    }

    pub(super) fn state(original: Option<&Original<'_>>, cell: &Value) -> TestResult {
        let expected = match original {
            None => "absent",
            Some(Original::Null) => "null",
            Some(Original::Error(_)) => "unreadable",
            Some(_) => "invalid",
        };
        require(
            source_values::marker_source_value(cell)?.is_none()
                && field(cell, "state")? == expected,
            "original inventory source state differs",
        )
    }

    pub(super) fn owned(
        self,
        original: Option<&Original<'_>>,
        cell: &Value,
        compare: impl FnOnce(Self, &StructValue<'_>, &Value) -> TestResult,
    ) -> TestResult {
        if let Some(Original::Struct(original)) = original {
            compare(self, original, self.present(cell)?)
        } else {
            Self::state(original, cell)
        }
    }

    pub(super) fn array(
        self,
        original: Option<&Original<'_>>,
        cell: &Value,
        mut compare: impl FnMut(Self, &Original<'_>, &Value) -> TestResult,
    ) -> TestResult {
        let Some(Original::Array(values)) = original else {
            return Self::state(original, cell);
        };
        let rows = self
            .present(cell)?
            .as_array()
            .ok_or("original inventory array")?;
        require(
            values.len() == rows.len(),
            "inventory array lost original slots",
        )?;
        for (original, row) in values.iter().zip(rows) {
            compare(self, original, row)?;
        }
        Ok(())
    }

    pub(super) fn unit(
        self,
        original: &StructValue<'_>,
        row: &Value,
        projected: &[&str],
    ) -> TestResult {
        let mut consumed = Vec::new();
        for &name in projected {
            if matches!(
                field(field(row, name)?, "state")?.as_str(),
                Some("present" | "null" | "absent")
            ) {
                consumed.push(name);
            }
        }
        original_arena::verify_members(original, row, &consumed, self.encrypted)?;
        Ok(())
    }

    pub(super) fn reference(self, original: Option<&Original<'_>>, cell: &Value) -> TestResult {
        let (guid, status) = match original {
            Some(Original::Reference(target)) => {
                let row = self.present(cell)?;
                self.leaf(
                    field(row, "targetRecordIndex")?,
                    &json!(target.record_index()),
                )?;
                self.leaf(field(row, "recordPath")?, &json!(target.record_path()))?;
                self.leaf(field(row, "targetType")?, &json!(target.type_name()))?;
                (target.guid(), "present")
            }
            Some(Original::Error(ValueError::DanglingReference { guid })) => (*guid, "dangling"),
            Some(Original::Error(ValueError::UnexpectedReferenceType { guid, .. })) => {
                (*guid, "unexpectedTargetType")
            }
            _ => return Self::state(original, cell),
        };
        let row = self.present(cell)?;
        self.leaf(field(row, "guid")?, &json!(guid.to_string()))?;
        require(
            field(row, "status")? == status,
            "original inventory Reference status differs",
        )
    }

    pub(super) fn weak(self, original: Option<&Original<'_>>, cell: &Value) -> TestResult {
        let Some(Original::Reference(reference)) = original else {
            return Self::state(original, cell);
        };
        let row = self.present(cell)?;
        self.leaf(
            field(row, "recordGuid")?,
            &json!(reference.guid().to_string()),
        )?;
        self.leaf(
            field(row, "targetRecordIndex")?,
            &json!(reference.record_index()),
        )?;
        self.leaf(field(row, "recordPath")?, &json!(reference.record_path()))?;
        let target = field(row, "target")?;
        self.leaf(field(target, "sourceType")?, &json!(reference.type_name()))?;
        let kind = if let Some(location) = reference.location() {
            self.leaf(field(target, "location")?, &json!(location.as_str()))?;
            "instance"
        } else {
            "record"
        };
        require(
            field(target, "type")? == kind,
            "original inventory WeakPointer target differs",
        )
    }
}

pub(super) fn field<'row>(row: &'row Value, name: &str) -> TestResult<&'row Value> {
    row.get(name)
        .ok_or_else(|| "required inventory field".into())
}

pub(super) fn require(condition: bool, message: &'static str) -> TestResult {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}
