// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::borrow::Cow;
use std::sync::{Arc, OnceLock};

use schemars::{JsonSchema, Schema, SchemaGenerator};
use serde::{Serialize, Serializer};

use crate::projection_schema;
use crate::source_provenance::mode::EncryptionMarker;
use crate::source_use::{SourceUse, SourceUseRef};
use crate::{Assessment, EvidenceMode, EvidenceStatus, ProvenanceMode};

#[path = "field_origin_accumulator.rs"]
mod accumulator;
use self::accumulator::OriginFacts;
pub(crate) use self::accumulator::{OriginAccumulator, OriginContribution};

#[path = "origin_pool.rs"]
mod origin_pool;
use self::origin_pool::BoundFields;
pub(crate) use self::origin_pool::OriginPool;

#[path = "field_origin_refs.rs"]
mod refs;

#[cfg(test)]
#[path = "field_origin_pool_tests.rs"]
mod pool_tests;

#[cfg(test)]
#[path = "field_origin_shared_tests.rs"]
mod shared_tests;

use self::refs::OriginRefs;

/// Shared authoritative uses and the immediate filter index for one data value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldOrigin {
    fields: Arc<BoundFields>,
}

#[derive(Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = correlate_schema)]
struct OriginFields<'a> {
    contains_encrypted_source: Option<bool>,
    #[schemars(with = "Vec<SourceUseRef>")]
    source_uses_refs: &'a OriginRefs,
    source_set_complete: bool,
}

/// A contributor set shared by values from the same source inventory.
#[derive(Debug)]
pub struct SharedFieldOrigin {
    identity: Arc<OriginPool>,
    assessed: Option<SharedFields>,
}

#[derive(Debug)]
struct SharedFields {
    contains_encrypted_source: Option<bool>,
    source_uses_refs: Arc<[SourceUseRef]>,
    source_set_complete: bool,
    fields: OnceLock<Arc<BoundFields>>,
    mode: ProvenanceMode,
}

impl SharedFieldOrigin {
    pub(crate) fn new<'a>(
        identity: Arc<OriginPool>,
        uses: impl IntoIterator<Item = &'a SourceUse>,
        complete: bool,
        mode: ProvenanceMode,
    ) -> Self {
        let facts =
            OriginFacts::measure(uses.into_iter().map(SourceUse::description), complete, mode);
        Self::from_facts(identity, facts)
    }

    fn from_facts(identity: Arc<OriginPool>, facts: OriginFacts) -> Self {
        Self {
            identity,
            assessed: Some(SharedFields {
                contains_encrypted_source: facts.contains_encrypted_source,
                source_uses_refs: facts.references.into(),
                source_set_complete: facts.source_set_complete,
                fields: OnceLock::new(),
                mode: facts.mode,
            }),
        }
    }

    pub(crate) fn unassessed(identity: &Arc<OriginPool>) -> Self {
        Self {
            identity: Arc::clone(identity),
            assessed: None,
        }
    }

    #[must_use]
    pub(crate) fn references(&self) -> &[SourceUseRef] {
        self.assessed
            .as_ref()
            .map_or(&[], |fields| &fields.source_uses_refs)
    }

    pub(crate) fn belongs_to(&self, identity: &Arc<OriginPool>) -> bool {
        Arc::ptr_eq(&self.identity, identity)
    }
}

impl SharedFields {
    fn fields_with(&self, pool: &OriginPool, mut local: OriginFacts) -> Arc<BoundFields> {
        local
            .references
            .retain(|reference| self.source_uses_refs.binary_search(reference).is_err());
        let source_set_complete = self.source_set_complete && local.source_set_complete;
        let contains_encrypted_source = match (
            self.contains_encrypted_source,
            local.contains_encrypted_source,
        ) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (Some(false), Some(false)) if source_set_complete => Some(false),
            _ => None,
        };
        if self.mode == ProvenanceMode::MarkersOnly {
            return pool.markers(contains_encrypted_source, source_set_complete);
        }
        if self.source_uses_refs.is_empty() && local.references.is_empty() {
            return pool.full(
                contains_encrypted_source,
                source_set_complete,
                OriginRefs::Flat(Box::default()),
            );
        }
        if local.references.is_empty()
            && source_set_complete == self.source_set_complete
            && contains_encrypted_source == self.contains_encrypted_source
        {
            return Arc::clone(self.fields.get_or_init(|| {
                pool.full(
                    contains_encrypted_source,
                    source_set_complete,
                    OriginRefs::Basis(Arc::clone(&self.source_uses_refs)),
                )
            }));
        }
        pool.full(
            contains_encrypted_source,
            source_set_complete,
            OriginRefs::shared(&self.source_uses_refs, local.references),
        )
    }
}

/// Correlates immediate-origin markers and requires distinct, nonempty references.
pub(crate) fn correlate_schema(schema: &mut Schema) {
    projection_schema::require_properties(schema);
    let constraint = schemars::json_schema!({
        "properties": {
            "sourceUsesRefs": {
                "uniqueItems": true,
                "items": {"type": "string", "minLength": 1}
            }
        },
        "allOf": [
            {
                "if": {
                    "properties": {"containsEncryptedSource": {"const": false}},
                    "required": ["containsEncryptedSource"]
                },
                "then": {"properties": {"sourceSetComplete": {"const": true}}}
            },
            {
                "if": {
                    "properties": {"sourceUsesRefs": {"maxItems": 0}},
                    "required": ["sourceUsesRefs"]
                },
                "then": {
                    "if": {
                        "properties": {"sourceSetComplete": {"const": true}},
                        "required": ["sourceSetComplete"]
                    },
                    "then": {"properties": {"containsEncryptedSource": {"const": false}}},
                    "else": {"properties": {"containsEncryptedSource": {"type": "null"}}}
                }
            }
        ]
    })
    .to_value();
    if let Some(all) = schema
        .get_mut("allOf")
        .and_then(|value| value.as_array_mut())
    {
        if !all.contains(&constraint) {
            all.push(constraint);
        }
    } else {
        schema.insert("allOf".into(), vec![constraint].into());
    }
}

impl FieldOrigin {
    pub(crate) fn unassessed(pool: &OriginPool) -> Self {
        Self {
            fields: pool.unassessed(),
        }
    }

    /// Reports whether this field's contributors were assessed.
    #[must_use]
    pub fn evidence_mode(&self) -> EvidenceMode {
        match self.fields.source_uses_refs {
            OriginRefs::Unassessed => EvidenceMode::ValuesOnly,
            _ => EvidenceMode::Checked,
        }
    }

    pub(crate) fn new<'a>(
        pool: &OriginPool,
        uses: impl IntoIterator<Item = &'a SourceUse>,
        complete: bool,
        mode: ProvenanceMode,
    ) -> Self {
        Self::from_facts(
            pool,
            OriginFacts::measure(uses.into_iter().map(SourceUse::description), complete, mode),
        )
    }

    fn from_facts(pool: &OriginPool, facts: OriginFacts) -> Self {
        let fields = match facts.mode {
            ProvenanceMode::Full => pool.full(
                facts.contains_encrypted_source,
                facts.source_set_complete,
                OriginRefs::flat(facts.references),
            ),
            ProvenanceMode::MarkersOnly => {
                pool.markers(facts.contains_encrypted_source, facts.source_set_complete)
            }
        };
        Self { fields }
    }

    pub(crate) fn belongs_to(&self, pool: &OriginPool) -> bool {
        pool.owns(&self.fields)
    }

    /// Returns true for any proved encrypted contributor, false only for a complete unencrypted set.
    #[must_use]
    pub fn contains_encrypted_source(&self) -> Option<bool> {
        self.fields.summary.contains_encrypted_source
    }

    /// Reports the evidence profile of this field.
    #[must_use]
    pub fn provenance_mode(&self) -> ProvenanceMode {
        self.fields.summary.mode
    }

    /// Returns the exact contributing use references in the full evidence profile.
    /// Shared origins cache expanded lists. Use [`Self::iter_source_use_refs`] for one pass.
    #[must_use]
    pub fn source_uses_refs(&self) -> &[SourceUseRef] {
        self.fields.source_uses_refs.as_slice()
    }

    /// Iterates distinct contributor references in wire order without expanding shared storage.
    pub fn iter_source_use_refs(&self) -> impl ExactSizeIterator<Item = &SourceUseRef> {
        self.fields.source_uses_refs.iter()
    }

    /// Returns completeness of this contribution set, independently of source or export health.
    #[must_use]
    pub fn source_set_complete(&self) -> bool {
        self.fields.summary.source_set_complete
    }
}

impl Serialize for FieldOrigin {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.evidence_mode() == EvidenceMode::ValuesOnly {
            return Assessment::<()>::Skipped {
                evidence: EvidenceStatus::Unassessed,
            }
            .serialize(serializer);
        }
        match self.provenance_mode() {
            ProvenanceMode::Full => OriginFields {
                contains_encrypted_source: self.contains_encrypted_source(),
                source_uses_refs: &self.fields.source_uses_refs,
                source_set_complete: self.source_set_complete(),
            }
            .serialize(serializer),
            ProvenanceMode::MarkersOnly => EncryptionMarker {
                contains_encrypted_source: self.contains_encrypted_source(),
            }
            .serialize(serializer),
        }
    }
}

impl JsonSchema for FieldOrigin {
    fn schema_name() -> Cow<'static, str> {
        "FieldOrigin".into()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        OriginFields::json_schema(generator)
    }
}

impl FieldOrigin {
    pub(crate) fn from_wire(
        contains_encrypted_source: Option<bool>,
        source_uses_refs: Vec<SourceUseRef>,
        source_set_complete: bool,
    ) -> Result<Self, &'static str> {
        // Decoded wire data has its own states and cannot belong to a live inventory.
        static DECODED: OnceLock<OriginPool> = OnceLock::new();
        if contains_encrypted_source == Some(false) && !source_set_complete {
            return Err("unencrypted field origin requires complete contributors");
        }
        let empty_marker = if source_set_complete {
            Some(false)
        } else {
            None
        };
        if source_uses_refs.is_empty() && contains_encrypted_source != empty_marker {
            return Err("empty contributor origin has an inconsistent marker");
        }
        Ok(Self {
            fields: DECODED.get_or_init(OriginPool::default).full(
                contains_encrypted_source,
                source_set_complete,
                OriginRefs::flat(source_uses_refs),
            ),
        })
    }
}
