// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::mem::discriminant;

use p4kx_extraction::{
    FieldOrigin, FieldOrigins, RecordJsonLocation, SourceScope, SourceUseRole, SourceUses,
};

use crate::field_change_evidence::{Coordinates, OperandEvidence};
use crate::field_reference_evidence::ReferenceMember;
use crate::record_report::FieldChangeReport;
use crate::report_origins::{ReportOriginsError, put};
use crate::value_report::ValueReport;
use crate::{ChangedValue, FieldChange, RecordSide, Value};

pub(crate) struct BodyOrigins<'a> {
    pub(crate) uses: &'a SourceUses,
    pub(crate) old: Option<&'a SourceScope>,
    pub(crate) new: Option<&'a SourceScope>,
}

impl BodyOrigins<'_> {
    pub(crate) fn write(
        &self,
        fields: &mut FieldOrigins,
        path: &str,
        change: &FieldChange<'_>,
        reported: &FieldChangeReport<'_>,
    ) -> Result<(), ReportOriginsError> {
        let evidence = change.evidence.as_deref();
        let location = evidence.map(|body| &body.path);
        put(fields, &format!("{path}/path"), self.origin(location)?)?;
        for (name, wire, original, operand) in [
            (
                "old",
                reported.old.as_ref(),
                change.old_value(),
                evidence.and_then(|body| body.old.as_ref()),
            ),
            (
                "new",
                reported.new.as_ref(),
                change.new_value(),
                evidence.and_then(|body| body.new.as_ref()),
            ),
        ] {
            if let Some(wire) = wire {
                self.side(fields, &format!("{path}/{name}"), wire, original, operand)?;
            }
        }
        Ok(())
    }

    pub(crate) fn decision(
        &self,
        field: &FieldChange<'_>,
    ) -> Result<FieldOrigin, ReportOriginsError> {
        let Some(evidence) = field.evidence.as_deref() else {
            return Ok(self.uses.origin(&[], false));
        };
        let mut sites = vec![&evidence.path];
        let (old, new) = (field.old_value(), field.new_value());
        let present = matches!((old, new), (Some(_), Some(_)));
        let (compare_value, compare_at) = match (old, new) {
            (
                Some(ChangedValue::Value(Value::Reference(a))),
                Some(ChangedValue::Value(Value::Reference(b))),
            ) => (true, a.guid() == b.guid()),
            (Some(ChangedValue::Value(a)), Some(ChangedValue::Value(b))) => {
                (discriminant(a) == discriminant(b), false)
            }
            (Some(ChangedValue::Struct(_)), Some(ChangedValue::Struct(_))) => (true, false),
            _ => (false, false),
        };
        for (operand, value) in [(evidence.old.as_ref(), old), (evidence.new.as_ref(), new)] {
            let Some(operand) = operand else { continue };
            if let Some((route, link)) = operand.link() {
                sites.extend([route, link.kind()]);
                if compare_value {
                    sites.push(link.member(ReferenceMember::Guid));
                    if compare_at
                        && matches!(value, Some(ChangedValue::Value(Value::Reference(target))) if target.location().is_some())
                    {
                        sites.push(link.member(ReferenceMember::At));
                    }
                }
            } else {
                sites.extend([&operand.route, &operand.kind]);
                if compare_value {
                    sites.push(&operand.value);
                }
            }
        }
        let origin = self.origin_as(sites, Some(SourceUseRole::Selector))?;
        Ok(self.uses.origin_with_origins([&origin], present)?)
    }

    fn side(
        &self,
        fields: &mut FieldOrigins,
        path: &str,
        wire: &ValueReport<'_>,
        original: Option<&ChangedValue<'_>>,
        operand: Option<&OperandEvidence>,
    ) -> Result<(), ReportOriginsError> {
        let kind = match operand.and_then(OperandEvidence::link) {
            Some((route, link)) => self.origin([route, link.kind()])?,
            _ => self.origin(
                operand
                    .into_iter()
                    .flat_map(|proof| [&proof.route, &proof.kind]),
            )?,
        };
        put(fields, &format!("{path}/type"), kind)?;
        match wire {
            ValueReport::Null => Ok(()),
            ValueReport::Reference(_) => self.reference(fields, path, original, operand),
            _ => {
                let value = self.origin(
                    operand
                        .into_iter()
                        .flat_map(|proof| [&proof.route, &proof.value]),
                )?;
                put(fields, &format!("{path}/value"), value)
            }
        }
    }

    fn reference(
        &self,
        fields: &mut FieldOrigins,
        path: &str,
        original: Option<&ChangedValue<'_>>,
        operand: Option<&OperandEvidence>,
    ) -> Result<(), ReportOriginsError> {
        let at = matches!(
            original,
            Some(ChangedValue::Value(Value::Reference(target))) if target.location().is_some()
        )
        .then_some(ReferenceMember::At);
        for member in [
            ReferenceMember::Guid,
            ReferenceMember::RecordPath,
            ReferenceMember::Type,
        ]
        .into_iter()
        .chain(at)
        {
            let evidence = match operand.and_then(OperandEvidence::link) {
                Some((route, link)) => self.origin([route, link.member(member)])?,
                _ => self.uses.origin(&[], false),
            };
            put(
                fields,
                &format!("{path}/value/{}", member.field()),
                evidence,
            )?;
        }
        Ok(())
    }

    fn origin<'a>(
        &self,
        coordinates: impl IntoIterator<Item = &'a Coordinates>,
    ) -> Result<FieldOrigin, ReportOriginsError> {
        self.origin_as(coordinates, None)
    }

    fn origin_as<'a>(
        &self,
        coordinates: impl IntoIterator<Item = &'a Coordinates>,
        role: Option<SourceUseRole>,
    ) -> Result<FieldOrigin, ReportOriginsError> {
        let mut complete = true;
        let mut observations = Vec::new();
        for set in coordinates {
            complete &= set.complete;
            for input in &set.uses {
                let scope = match input.side {
                    RecordSide::Old => self.old,
                    RecordSide::New => self.new,
                };
                let fact = RecordJsonLocation::of(input.coordinate);
                if let Some((scope, location)) = scope.zip(fact) {
                    observations.push(scope.at(location.location, role.unwrap_or(input.role))?);
                } else {
                    complete = false;
                }
            }
        }
        let complete = complete && !observations.is_empty();
        Ok(self.uses.origin(&observations, complete))
    }
}
