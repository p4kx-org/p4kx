// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::sync::Arc;

use crate::field_origin::OriginAccumulator;
use crate::source_evidence_error::{self, SourceEvidenceError};
use crate::{EvidenceMode, ProvenanceMode};
use crate::{
    FieldOrigin, SharedFieldOrigin, SourceUse, SourceUseRef, SourceUseRole, SourceValue,
    SourcedValue,
};

use super::SourceUses;

// Large unions can repeat a shared declaration basis for many physical mounts.
const LARGE_ORIGIN_UNION: usize = 32;

impl SourceUses {
    /// Verifies that references identify attempted observations in this capture.
    ///
    /// # Errors
    /// Returns an error for a foreign reference, unexpected role or unavailable registry.
    pub fn verify_attempted_uses(
        &self,
        references: &[SourceUseRef],
    ) -> Result<(), SourceEvidenceError> {
        if references.is_empty() {
            return Ok(());
        }
        let registry = source_evidence_error::lock(&self.registry)?;
        for reference in references {
            let registered = registry
                .uses
                .contribution(reference)
                .ok_or(SourceEvidenceError::ForeignEvidence)?;
            let original = registered.id.retain();
            let same_observation = original
                .registered_text()
                .zip(reference.registered_text())
                .is_some_and(|(original, supplied)| Arc::ptr_eq(original, supplied));
            if !same_observation {
                return Err(SourceEvidenceError::ForeignEvidence);
            }
            if registered.role != SourceUseRole::Attempted {
                return Err(SourceEvidenceError::UnexpectedUseRole);
            }
        }
        drop(registry);
        Ok(())
    }

    pub(crate) fn shared_origin_from_uses<'source>(
        &self,
        uses: impl IntoIterator<Item = &'source SourceUse>,
        complete: bool,
    ) -> Result<SharedFieldOrigin, SourceEvidenceError> {
        if self.evidence == EvidenceMode::ValuesOnly {
            self.check_identities(uses)?;
            return Ok(SharedFieldOrigin::unassessed(&self.identity));
        }
        Ok(self
            .measure_uses(uses, complete)?
            .finish_shared(Arc::clone(&self.identity)))
    }

    pub(crate) fn origin_with_shared_uses<'source>(
        &self,
        shared: &SharedFieldOrigin,
        uses: impl IntoIterator<Item = &'source SourceUse>,
        complete: bool,
    ) -> Result<FieldOrigin, SourceEvidenceError> {
        if !shared.belongs_to(&self.identity) {
            return Err(SourceEvidenceError::ForeignEvidence);
        }
        if self.evidence == EvidenceMode::ValuesOnly {
            self.check_identities(uses)?;
            return Ok(FieldOrigin::unassessed(&self.identity));
        }
        Ok(self
            .measure_uses(uses, complete)?
            .finish_with_shared(shared))
    }

    fn check_identities<'a>(
        &self,
        uses: impl IntoIterator<Item = &'a SourceUse>,
    ) -> Result<(), SourceEvidenceError> {
        if uses
            .into_iter()
            .any(|used| !Arc::ptr_eq(&used.identity, &self.identity))
        {
            return Err(SourceEvidenceError::ForeignEvidence);
        }
        Ok(())
    }

    fn measure_uses<'source>(
        &self,
        uses: impl IntoIterator<Item = &'source SourceUse>,
        complete: bool,
    ) -> Result<OriginAccumulator, SourceEvidenceError> {
        let mut origin = OriginAccumulator::new(complete, self.mode);
        for incoming in uses {
            if !Arc::ptr_eq(&incoming.identity, &self.identity) {
                return Err(SourceEvidenceError::ForeignEvidence);
            }
            origin.observe(incoming.description().into());
        }
        Ok(origin)
    }

    /// Combines observed origins through this capture's physical source registry.
    ///
    /// # Errors
    /// Returns an error when referenced physical observations are unavailable.
    pub fn value_with_origins<T>(
        &self,
        value: SourceValue<T>,
        origins: &[&FieldOrigin],
    ) -> Result<SourcedValue<T>, SourceEvidenceError> {
        if let [origin] = origins
            && let Some(origin) = self.reuse_single_full_origin(origin)?
        {
            return Ok(SourcedValue::new(value, origin));
        }
        let origin = self.origin_with_origins(origins.iter().copied(), true)?;
        Ok(SourcedValue::new(value, origin))
    }

    fn reuse_single_full_origin(
        &self,
        origin: &FieldOrigin,
    ) -> Result<Option<FieldOrigin>, SourceEvidenceError> {
        if self.mode != ProvenanceMode::Full || origin.provenance_mode() != ProvenanceMode::Full {
            return Ok(None);
        }
        let registry = source_evidence_error::lock(&self.registry)?;
        if !origin.belongs_to(&self.identity) {
            return Err(SourceEvidenceError::ForeignEvidence);
        }
        // An authoritative origin already stores its contributor IDs in canonical order.
        let mut metadata =
            OriginAccumulator::new(origin.source_set_complete(), ProvenanceMode::MarkersOnly);
        for reference in origin.iter_source_use_refs() {
            let contribution = registry
                .uses
                .contribution(reference)
                .ok_or(SourceEvidenceError::ForeignEvidence)?;
            if !contribution.role.contributes() {
                return Ok(None);
            }
            metadata.observe(contribution);
        }
        drop(registry);
        Ok(metadata.matches_metadata(origin).then(|| origin.clone()))
    }

    /// Adds already captured contributions to a value while retaining its state and payload.
    ///
    /// # Errors
    /// Returns an error when any origin is foreign or its original observations are unavailable.
    pub fn add_value_origins<T>(
        &self,
        value: SourcedValue<T>,
        origins: &[&FieldOrigin],
    ) -> Result<SourcedValue<T>, SourceEvidenceError> {
        let origins = std::iter::once(value.origin()).chain(origins.iter().copied());
        let origin = self.origin_with_origins(origins, true)?;
        Ok(value.with_origin(origin))
    }

    /// Binds an aggregate to its already registered contributors and local completeness.
    /// In full mode the iterator runs under the inventory lock and must not re-enter it.
    ///
    /// # Errors
    /// Rejects foreign or missing contributions and sealed or interrupted inventories.
    pub fn origin_with_origins<'a>(
        &self,
        origins: impl IntoIterator<Item = &'a FieldOrigin>,
        complete: bool,
    ) -> Result<FieldOrigin, SourceEvidenceError> {
        Ok(self.measure_origins(None, origins, complete)?.map_or_else(
            || FieldOrigin::unassessed(&self.identity),
            |facts| facts.finish(&self.identity),
        ))
    }

    /// Shares the registered contributors of several fields as one basis.
    /// In full mode the iterator runs under the inventory lock and must not re-enter it.
    ///
    /// # Errors
    /// Rejects foreign or missing contributions and sealed or interrupted inventories.
    pub fn shared_origin_with_origins<'a>(
        &self,
        origins: impl IntoIterator<Item = &'a FieldOrigin>,
        complete: bool,
    ) -> Result<SharedFieldOrigin, SourceEvidenceError> {
        Ok(self.measure_origins(None, origins, complete)?.map_or_else(
            || SharedFieldOrigin::unassessed(&self.identity),
            |facts| facts.finish_shared(Arc::clone(&self.identity)),
        ))
    }

    /// Binds local field origins to a shared contributor set from this inventory.
    /// In full mode the iterator runs under the inventory lock and must not re-enter it.
    ///
    /// # Errors
    /// Rejects foreign, missing or drained contributions and sealed or interrupted inventories.
    pub fn origin_with_shared_origins<'a>(
        &self,
        shared: &SharedFieldOrigin,
        origins: impl IntoIterator<Item = &'a FieldOrigin>,
        complete: bool,
    ) -> Result<FieldOrigin, SourceEvidenceError> {
        Ok(self
            .measure_origins(Some(shared), origins, complete)?
            .map_or_else(
                || FieldOrigin::unassessed(&self.identity),
                |facts| facts.finish_with_shared(shared),
            ))
    }

    fn measure_origins<'a>(
        &self,
        shared: Option<&SharedFieldOrigin>,
        origins: impl IntoIterator<Item = &'a FieldOrigin>,
        complete: bool,
    ) -> Result<Option<OriginAccumulator>, SourceEvidenceError> {
        let registry = source_evidence_error::lock(&self.registry)?;
        if let Some(basis) = shared
            && (!basis.belongs_to(&self.identity) || !registry.retains_basis(basis.references()))
        {
            return Err(SourceEvidenceError::ForeignEvidence);
        }
        if self.evidence == EvidenceMode::ValuesOnly {
            drop(registry);
            if origins
                .into_iter()
                .any(|origin| !origin.belongs_to(&self.identity))
            {
                return Err(SourceEvidenceError::ForeignEvidence);
            }
            return Ok(None);
        }
        let mut accumulator = OriginAccumulator::new(complete, self.mode);
        if self.mode == ProvenanceMode::MarkersOnly {
            drop(registry);
            for origin in origins {
                if !origin.belongs_to(&self.identity) {
                    return Err(SourceEvidenceError::ForeignEvidence);
                }
                accumulator.include_marker(origin);
            }
            return Ok(Some(accumulator));
        }
        let origins = origins.into_iter();
        let mut seen = (origins.size_hint().0 >= LARGE_ORIGIN_UNION).then(HashSet::new);
        for origin in origins {
            if !origin.belongs_to(&self.identity) {
                return Err(SourceEvidenceError::ForeignEvidence);
            }
            accumulator.include_completeness(origin.source_set_complete());
            for reference in origin.iter_source_use_refs() {
                if let Some(seen) = &mut seen
                    && !seen.insert(reference)
                {
                    continue;
                }
                let contribution = registry
                    .uses
                    .contribution(reference)
                    .ok_or(SourceEvidenceError::ForeignEvidence)?;
                accumulator.observe(contribution);
            }
        }
        drop(registry);
        drop(seen);
        Ok(Some(accumulator))
    }
}

#[cfg(test)]
#[path = "source_origin_union_tests.rs"]
mod tests;
