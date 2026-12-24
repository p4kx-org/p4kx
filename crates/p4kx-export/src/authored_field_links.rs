// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    DataType, EvidenceMode, SourceUse, SourceUseRole, SourceUses, SourceValue, SourcedValue, Value,
};

use super::{Fact, Observed};
use crate::catalog_read::original::OriginalValuePart;
use crate::catalog_v3::authored_link::{self as link, HealthLink};
use crate::definition_reference::DefinitionStatus;
use crate::guid_text::CatalogGuid;
use crate::source_fields::{FieldError, FieldViolation};
use crate::source_value_catalog::{
    SourcePayload, SourceRecordReference, SourceWeakReference, read_reference_payload,
};
use crate::{CatalogError, ExportAccountingError};

#[path = "authored_field_link_arrays.rs"]
mod arrays;

pub(in crate::catalog_v3) type ReferenceCell<'source> =
    SourcedValue<Box<SourceRecordReference<'source>>>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReferenceCardinality {
    Scalar,
    Array,
}

impl<'scope, 'read, 'source> Observed<'_, 'scope, 'read, 'source> {
    pub(in crate::catalog_v3) fn guid(
        &self,
        name: &str,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourcedValue<CatalogGuid>, CatalogError> {
        self.scalar(name, "a nullable Guid", notes, |fact| {
            Ok(match fact.value() {
                Value::Guid(value) => Some(CatalogGuid(*value)),
                _ => None,
            })
        })
    }

    pub(in crate::catalog_v3) fn selector_use(
        &self,
        name: &str,
    ) -> Result<Option<SourceUse>, CatalogError> {
        if self.originals.sources().evidence_mode() == EvidenceMode::ValuesOnly {
            return Ok(None);
        }
        self.originals
            .field(self.owner, name)?
            .map(|(_, fact)| fact.observe(OriginalValuePart::Value, SourceUseRole::Selector))
            .transpose()
    }

    pub(in crate::catalog_v3) fn link(
        &self,
        name: &str,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourcedValue<HealthLink<'source>>, CatalogError> {
        self.read_link(
            name,
            "a nullable Reference or weak pointer",
            None,
            notes,
            |fact, sources, selectors| {
                if fact.field().storage().data_type() == DataType::Reference {
                    return Ok(self
                        .decode_record_link(fact, sources, selectors)?
                        .map(|(part, value)| (part, HealthLink::RecordReference { value })));
                }
                link::read(fact, sources)
            },
        )
    }

    pub(in crate::catalog_v3) fn record_link(
        &self,
        name: &str,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourcedValue<Box<SourceRecordReference<'source>>>, CatalogError> {
        self.read_link(
            name,
            "a nullable Reference",
            None,
            notes,
            |fact, sources, selectors| self.decode_record_link(fact, sources, selectors),
        )
    }

    /// Reads a scalar Reference whose original declaration names the expected family.
    pub(in crate::catalog_v3) fn record_link_to(
        &self,
        name: &str,
        target_type: &'static str,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourcedValue<Box<SourceRecordReference<'source>>>, CatalogError> {
        self.read_link(
            name,
            "a nullable Reference",
            Some((DataType::Reference, Some(target_type))),
            notes,
            |fact, sources, selectors| self.decode_record_link(fact, sources, selectors),
        )
    }

    /// Reads a scalar weak pointer to its exact declared family.
    pub(in crate::catalog_v3) fn weak_link_to(
        &self,
        name: &str,
        target_type: &'static str,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourcedValue<Box<SourceWeakReference<'source>>>, CatalogError> {
        self.weak_link(name, Some(target_type), notes)
    }

    /// Reads a scalar weak pointer, optionally restricting its declared family.
    pub(in crate::catalog_v3) fn weak_link(
        &self,
        name: &str,
        target_type: Option<&str>,
        notes: &mut Vec<FieldError>,
    ) -> Result<SourcedValue<Box<SourceWeakReference<'source>>>, CatalogError> {
        self.read_link(
            name,
            "a nullable WeakPointer",
            Some((DataType::WeakPointer, target_type)),
            notes,
            |fact, sources, _| decode_weak_link(fact, sources),
        )
    }

    /// Reads an authored Reference or a weak pointer whose admitted target is a Record.
    pub(in crate::catalog_v3) fn record_or_weak_record_link(
        &self,
        name: &str,
        notes: &mut Vec<FieldError>,
    ) -> Result<ReferenceCell<'source>, CatalogError> {
        self.read_link(
            name,
            "a nullable Reference or weak Record pointer",
            None,
            notes,
            |fact, sources, selectors| {
                if fact.field().storage().data_type() != DataType::WeakPointer {
                    return self.decode_record_link(fact, sources, selectors);
                }
                let Some((part, HealthLink::WeakReference { value })) = link::read(fact, sources)?
                else {
                    return Ok(None);
                };
                let Some(record) = value.into_record() else {
                    return Ok(None);
                };
                if fact.collects_evidence() {
                    selectors
                        .push(fact.observe(OriginalValuePart::DataType, SourceUseRole::Selector)?);
                }
                Ok(Some((part, Box::new(record))))
            },
        )
    }

    fn reject_link_declaration<T>(
        &self,
        fact: &Fact<'scope, 'read, 'source>,
        expected: (DataType, Option<&str>),
        cardinality: ReferenceCardinality,
        notes: &mut Vec<FieldError>,
        selectors: &mut Vec<SourceUse>,
    ) -> Result<Option<SourcedValue<T>>, CatalogError> {
        let storage = fact.field().storage();
        let checked = fact.collects_evidence();
        if checked {
            for part in [OriginalValuePart::DataType, OriginalValuePart::IsArray] {
                selectors.push(fact.observe(part, SourceUseRole::Selector)?);
            }
        }
        let mut declaration_error = None;
        if storage.data_type() == expected.0
            && storage.is_array() == (cardinality == ReferenceCardinality::Array)
        {
            if checked {
                selectors.push(fact.observe(OriginalValuePart::Target, SourceUseRole::Selector)?);
            }
            let Some(expected_target) = expected.1 else {
                return Ok(None);
            };
            if storage.target() != u16::MAX {
                fact.check_input(self.input)?;
                let (declared_type, declaration) =
                    self.input.projected_struct_name(storage.target())?;
                selectors.extend(declaration);
                if declared_type == Ok(expected_target) {
                    return Ok(None);
                }
                declaration_error = declared_type.err();
            }
        }

        let path = self.owner.map_or_else(
            || Ok(String::new()),
            |owner| self.originals.logical_path(owner),
        )?;
        let violation = FieldViolation::rejected_declaration(
            self.structure()?,
            &path,
            fact.field(),
            declaration_error,
        );
        let body = self.capture.field_failure(&violation)?;
        notes.push(violation.into_error().with_body(body));

        if checked {
            selectors.push(self.kind()?);
            selectors.push(fact.observe(OriginalValuePart::FieldName, SourceUseRole::Selector)?);
        }
        let complete = declaration_error.is_none();
        let state = if complete {
            SourceValue::Unsupported
        } else {
            SourceValue::Unreadable
        };
        Ok(Some(
            self.originals.sources().value(state, selectors, complete),
        ))
    }

    fn decode_record_link(
        &self,
        fact: &Fact<'scope, 'read, 'source>,
        sources: &SourceUses,
        selectors: &mut Vec<SourceUse>,
    ) -> Result<Option<(OriginalValuePart, Box<SourceRecordReference<'source>>)>, CatalogError>
    {
        if fact.field().storage().data_type() != DataType::Reference {
            return Ok(None);
        }
        if matches!(fact.value(), Value::Reference(_)) {
            let observed = fact.reference_observation()?;
            let compatible =
                observed.matches_record_declaration(selectors, || self.originals.check_cancel())?;
            let SourcePayload::RecordReference { mut value } =
                read_reference_payload(observed, sources)?
            else {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            };
            if !compatible {
                value.status = DefinitionStatus::UnexpectedTargetType;
            }
            return Ok(Some((OriginalValuePart::Value, value)));
        }
        Ok(
            link::read(fact, sources)?.and_then(|(part, link)| match link {
                HealthLink::RecordReference { value } => Some((part, value)),
                HealthLink::WeakReference { .. } => None,
            }),
        )
    }

    fn read_link<T>(
        &self,
        name: &str,
        expected: &'static str,
        declaration: Option<(DataType, Option<&str>)>,
        notes: &mut Vec<FieldError>,
        decode: impl FnOnce(
            &Fact<'scope, 'read, 'source>,
            &SourceUses,
            &mut Vec<SourceUse>,
        ) -> Result<Option<(OriginalValuePart, T)>, CatalogError>,
    ) -> Result<SourcedValue<T>, CatalogError> {
        let Some((_, fact)) = self.originals.field(self.owner, name)? else {
            return self.absent();
        };
        let mut selectors = Vec::new();
        if let Some(declaration) = declaration
            && let Some(rejected) = self.reject_link_declaration(
                fact,
                declaration,
                ReferenceCardinality::Scalar,
                notes,
                &mut selectors,
            )?
        {
            return Ok(rejected);
        }
        let decoded = decode(fact, self.originals.sources(), &mut selectors)?;
        let (part, state) = self.link_state(name, fact, decoded, expected, notes)?;
        self.bind_link(fact, part, state, selectors)
    }

    fn link_state<T>(
        &self,
        name: &str,
        fact: &Fact<'scope, 'read, 'source>,
        decoded: Option<(OriginalValuePart, T)>,
        expected: &'static str,
        notes: &mut Vec<FieldError>,
    ) -> Result<(OriginalValuePart, SourceValue<T>), CatalogError> {
        Ok(match decoded {
            Some((part, target)) => (part, SourceValue::Present(target)),
            None => match fact.value() {
                Value::Null => (OriginalValuePart::Value, SourceValue::Null),
                Value::Struct(source) => (
                    OriginalValuePart::ConcreteType,
                    self.unsupported(fact, source, notes)?,
                ),
                other => (
                    OriginalValuePart::Value,
                    self.failure(name, other, expected, notes)?,
                ),
            },
        })
    }

    fn bind_link<T>(
        &self,
        fact: &Fact<'scope, 'read, 'source>,
        part: OriginalValuePart,
        state: SourceValue<T>,
        selectors: Vec<SourceUse>,
    ) -> Result<SourcedValue<T>, CatalogError> {
        let mut cell = self.field_datum(fact, part, state, SourceUseRole::Selector)?;
        for selector in selectors {
            cell.contribute(selector);
        }
        Ok(cell.into_cell(self.originals.sources()))
    }
}

fn decode_weak_link<'source>(
    fact: &Fact<'_, '_, 'source>,
    sources: &SourceUses,
) -> Result<Option<(OriginalValuePart, Box<SourceWeakReference<'source>>)>, CatalogError> {
    Ok(match link::read(fact, sources)? {
        Some((part, HealthLink::WeakReference { value })) => Some((part, value)),
        Some((_, HealthLink::RecordReference { .. })) | None => None,
    })
}
