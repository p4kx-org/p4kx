// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;
use std::collections::BTreeMap;

use p4kx_extraction::{EvidenceMode, Value};

use crate::catalog_read::original::{OriginalFlowFields, OriginalValueFact, OriginalValueSite};
use crate::resource_raw_policy::ResourceNumberContract;
use crate::{CatalogError, ExportAccountingError};

/// Exact scalar storage of one nonfinite source number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum FloatToken {
    Single(u32),
    Double(u64),
}

impl FloatToken {
    pub(crate) const fn read(value: &Value<'_>) -> Option<Self> {
        match value {
            Value::Single(value) if !value.is_finite() => Some(Self::Single(value.to_bits())),
            Value::Double(value) if !value.is_finite() => Some(Self::Double(value.to_bits())),
            _ => None,
        }
    }
}

/// The actual emitted named field or original value occurrence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum NumberOccurrence {
    NamedField,
    LootValue { ordinal: u64 },
    BlueprintValue { ordinal: u64 },
    TemplateValue { ordinal: u64 },
    ItemComponentValue { ordinal: u64 },
    ItemComponentRawValue { ordinal: u64 },
    ConfigurationValue { ordinal: u64 },
    ConfigurationRawValue { ordinal: u64 },
    AuthoredDefinitionValue { ordinal: u64 },
    AuthoredDefinitionRawValue { ordinal: u64 },
}

/// The emitted owner of an exact source scalar.
#[derive(Clone, Copy)]
pub(crate) enum AuthoredNumberOwner {
    ItemComponent,
    Configuration,
    Definition,
}

/// A lossless numeric token retained by the actual raw-field reader.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CapturedNumber {
    pub(crate) record_index: u32,
    pub(crate) occurrence: NumberOccurrence,
    pub(crate) field: String,
    pub(crate) token: FloatToken,
    pub(crate) source_type: String,
    pub(crate) contract: ResourceNumberContract,
}

impl CapturedNumber {
    /// Retains the exact original Single emitted by a selected component or definition.
    pub(crate) fn authored_single<'scope, 'read, 'source>(
        originals: &OriginalFlowFields<'scope, 'read, 'source>,
        fact: &OriginalValueFact<'scope, 'read, 'source>,
        owner: AuthoredNumberOwner,
    ) -> Result<Option<Self>, CatalogError> {
        Self::authored_typed(originals, fact, owner, ResourceNumberContract::Single)
    }

    /// Retains the exact original Double emitted by a selected definition.
    pub(crate) fn authored_double<'scope, 'read, 'source>(
        originals: &OriginalFlowFields<'scope, 'read, 'source>,
        fact: &OriginalValueFact<'scope, 'read, 'source>,
        owner: AuthoredNumberOwner,
    ) -> Result<Option<Self>, CatalogError> {
        Self::authored_typed(originals, fact, owner, ResourceNumberContract::Double)
    }

    fn authored_typed<'scope, 'read, 'source>(
        originals: &OriginalFlowFields<'scope, 'read, 'source>,
        fact: &OriginalValueFact<'scope, 'read, 'source>,
        owner: AuthoredNumberOwner,
        contract: ResourceNumberContract,
    ) -> Result<Option<Self>, CatalogError> {
        let Some(token) =
            FloatToken::read(fact.value()).filter(|_| contract.captures(fact.value()))
        else {
            return Ok(None);
        };
        let ordinal = fact.ordinal();
        let occurrence = match owner {
            AuthoredNumberOwner::ItemComponent => NumberOccurrence::ItemComponentValue { ordinal },
            AuthoredNumberOwner::Configuration => NumberOccurrence::ConfigurationValue { ordinal },
            AuthoredNumberOwner::Definition => {
                NumberOccurrence::AuthoredDefinitionValue { ordinal }
            }
        };
        Self::authored(originals, fact, occurrence, token, contract)
    }

    /// Retains an exact nonfinite scalar emitted inside an authored value subtree.
    pub(crate) fn authored_raw<'scope, 'read, 'source>(
        originals: &OriginalFlowFields<'scope, 'read, 'source>,
        fact: &OriginalValueFact<'scope, 'read, 'source>,
        owner: AuthoredNumberOwner,
    ) -> Result<Option<Self>, CatalogError> {
        let Some(token) = FloatToken::read(fact.value()) else {
            return Ok(None);
        };
        let ordinal = fact.ordinal();
        let occurrence = match owner {
            AuthoredNumberOwner::Configuration => {
                NumberOccurrence::ConfigurationRawValue { ordinal }
            }
            AuthoredNumberOwner::ItemComponent => {
                NumberOccurrence::ItemComponentRawValue { ordinal }
            }
            AuthoredNumberOwner::Definition => {
                NumberOccurrence::AuthoredDefinitionRawValue { ordinal }
            }
        };
        Self::authored(
            originals,
            fact,
            occurrence,
            token,
            ResourceNumberContract::Number,
        )
    }

    fn authored<'scope, 'read, 'source>(
        originals: &OriginalFlowFields<'scope, 'read, 'source>,
        fact: &OriginalValueFact<'scope, 'read, 'source>,
        occurrence: NumberOccurrence,
        token: FloatToken,
        contract: ResourceNumberContract,
    ) -> Result<Option<Self>, CatalogError> {
        if originals.sources().evidence_mode() == EvidenceMode::ValuesOnly {
            return Ok(None);
        }
        Ok(Some(Self {
            record_index: originals.record_index(),
            occurrence,
            field: originals.logical_path(fact)?,
            token,
            source_type: fact.owner_type().to_owned(),
            contract,
        }))
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct CapturedPosition {
    record_index: u32,
    occurrence: NumberOccurrence,
    field: String,
}

/// Local evidence committed only with its successfully returned canonical definition.
#[derive(Default)]
pub(crate) struct NumberCapture {
    values: RefCell<BTreeMap<CapturedPosition, CapturedScalar>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CapturedScalar {
    source_type: String,
    contract: ResourceNumberContract,
    token: FloatToken,
}

impl NumberCapture {
    pub(crate) fn retain(
        &self,
        record_index: u32,
        field: impl FnOnce() -> String,
        source_type: &str,
        contract: ResourceNumberContract,
        value: &Value<'_>,
    ) {
        self.retain_at(
            record_index,
            NumberOccurrence::NamedField,
            field,
            source_type,
            contract,
            value,
        );
    }

    /// Retains a nonfinite token only from this actual original Loot value visit.
    pub(crate) fn retain_loot(&self, site: &OriginalValueSite<'_, '_, '_, '_>) {
        self.retain_original(
            site,
            NumberOccurrence::LootValue {
                ordinal: site.ordinal(),
            },
        );
    }

    /// Retains a nonfinite token from this actual original Blueprint value visit.
    pub(crate) fn retain_blueprint(&self, site: &OriginalValueSite<'_, '_, '_, '_>) {
        self.retain_original(
            site,
            NumberOccurrence::BlueprintValue {
                ordinal: site.ordinal(),
            },
        );
    }

    fn retain_original(
        &self,
        site: &OriginalValueSite<'_, '_, '_, '_>,
        occurrence: NumberOccurrence,
    ) {
        self.retain_at(
            site.record_index(),
            occurrence,
            || site.logical_path().to_owned(),
            site.owner_type(),
            ResourceNumberContract::Number,
            site.value(),
        );
    }

    fn retain_at(
        &self,
        record_index: u32,
        occurrence: NumberOccurrence,
        field: impl FnOnce() -> String,
        source_type: &str,
        contract: ResourceNumberContract,
        value: &Value<'_>,
    ) {
        if let Some(token) = FloatToken::read(value) {
            self.values
                .borrow_mut()
                .entry(CapturedPosition {
                    record_index,
                    occurrence,
                    field: field(),
                })
                .or_insert_with(|| CapturedScalar {
                    source_type: source_type.to_owned(),
                    contract,
                    token,
                });
        }
    }

    /// Retains one consistent receipt for each actually emitted original numeric occurrence.
    pub(crate) fn deduplicate(
        values: Vec<CapturedNumber>,
    ) -> Result<Vec<CapturedNumber>, CatalogError> {
        if values.len() < 2 {
            return Ok(values);
        }
        let mut unique = BTreeMap::new();
        for value in values {
            let position = CapturedPosition {
                record_index: value.record_index,
                occurrence: value.occurrence,
                field: value.field,
            };
            let scalar = CapturedScalar {
                source_type: value.source_type,
                contract: value.contract,
                token: value.token,
            };
            match unique.entry(position) {
                std::collections::btree_map::Entry::Vacant(entry) => {
                    entry.insert(scalar);
                }
                std::collections::btree_map::Entry::Occupied(entry) => {
                    if entry.get() != &scalar {
                        return Err(ExportAccountingError::ConflictingSourceDatum.into());
                    }
                }
            }
        }
        Ok(Self {
            values: RefCell::new(unique),
        }
        .finish())
    }

    pub(crate) fn finish(self) -> Vec<CapturedNumber> {
        self.values
            .into_inner()
            .into_iter()
            .map(|(position, scalar)| CapturedNumber {
                record_index: position.record_index,
                occurrence: position.occurrence,
                field: position.field,
                source_type: scalar.source_type,
                contract: scalar.contract,
                token: scalar.token,
            })
            .collect()
    }
}

#[cfg(test)]
#[path = "catalog_number_capture_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "catalog_number_occurrence_tests.rs"]
mod occurrence_tests;
