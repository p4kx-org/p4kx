// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::num::NonZeroUsize;
use std::sync::Arc;

use p4kx_assembly::{
    ArchiveFiles, Entities, EntityNode, LoadoutError, LoadoutRecordCache, LoadoutRecordReader,
    LoadoutResolver,
};
use p4kx_extraction::{Archive, CancelToken, DataForge, ProvenanceMode};

use super::LoadoutOwnerSelection;
use crate::CatalogError;
use crate::catalog_queries::CatalogRecordSelection;
use crate::catalog_query_session;
use crate::catalog_v3::catalog_item_alignment::AlignmentOptions;
use crate::loadout::Wanted;
use crate::loadout::alignment::direct::{AlignmentCaches, DirectAlignment};
use crate::loadout::ledger::{CompleteInspections, MountFlagCapture};
use crate::loadout::resolution::LoadoutRetention;

const VISIT_RECORD_CACHE_ENTRIES: NonZeroUsize = NonZeroUsize::MIN.saturating_add(2_048 - 1);
const VISIT_RECORD_CACHE_BYTES: usize = 32 << 20;
const VISIT_XML_CACHE_ENTRIES: NonZeroUsize = NonZeroUsize::MIN.saturating_add(256 - 1);
const VISIT_XML_CACHE_BYTES: usize = 8 << 20;

#[derive(Clone, Copy)]
enum TargetRetention {
    Resolved,
    RootSelectors,
}

pub(super) struct ResolverInputs<'source> {
    pub(super) files: ArchiveFiles<'source>,
    pub(super) entities: Arc<Entities<'source>>,
    pub(super) records: Option<LoadoutRecordCache<'source>>,
    #[cfg(feature = "verification")]
    pub(super) timings: super::profile::OwnerTimings,
    alignment_options: Option<AlignmentOptions<'source>>,
    pub(super) complete_inspections: Option<CompleteInspections<'source>>,
    pub(super) alignment_cache: Option<AlignmentCaches>,
    pub(super) mount_flags: MountFlagCapture,
    pub(super) retention: LoadoutRetention,
}

impl<'source> ResolverInputs<'source> {
    pub(super) fn new(archive: &'source Archive, forge: &'source DataForge<'source>) -> Self {
        Self {
            files: ArchiveFiles::new(archive),
            entities: Arc::new(Entities::new(forge)),
            records: None,
            #[cfg(feature = "verification")]
            timings: super::profile::OwnerTimings::default(),
            alignment_options: None,
            complete_inspections: None,
            alignment_cache: None,
            mount_flags: MountFlagCapture::Normalized,
            retention: LoadoutRetention::Projection,
        }
    }

    pub(super) fn visit_record_cache(
        forge: &'source DataForge<'source>,
    ) -> LoadoutRecordCache<'source> {
        LoadoutRecordCache::new(forge, VISIT_RECORD_CACHE_ENTRIES, VISIT_RECORD_CACHE_BYTES)
    }

    pub(super) fn with_record_cache(mut self, records: LoadoutRecordCache<'source>) -> Self {
        self.records = Some(records);
        self
    }

    pub(super) fn for_visit(
        archive: &'source Archive,
        forge: &'source DataForge<'source>,
        records: LoadoutRecordCache<'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, CatalogError> {
        let mut inputs = Self::new_with_caches(archive, forge, records);
        inputs.alignment_options = Some(AlignmentOptions::read(forge, cancel)?);
        Ok(inputs)
    }

    pub(super) fn new_with_caches(
        archive: &'source Archive,
        forge: &'source DataForge<'source>,
        records: LoadoutRecordCache<'source>,
    ) -> Self {
        let mut inputs = Self::new(archive, forge).with_record_cache(records);
        inputs.files = inputs
            .files
            .with_xml_read_cache(VISIT_XML_CACHE_ENTRIES, VISIT_XML_CACHE_BYTES);
        inputs
    }

    pub(super) fn resolve_values(
        &self,
        want: Wanted,
        cancel: Option<&CancelToken>,
    ) -> Result<Result<EntityNode, LoadoutError>, CatalogError> {
        self.resolve_with_targets(want, cancel, TargetRetention::Resolved)
    }

    pub(super) fn resolve_weapon_owner(
        &self,
        want: Wanted,
        cancel: Option<&CancelToken>,
    ) -> Result<Result<EntityNode, LoadoutError>, CatalogError> {
        self.resolve_with_targets(want, cancel, TargetRetention::RootSelectors)
    }

    fn resolve_with_targets(
        &self,
        want: Wanted,
        cancel: Option<&CancelToken>,
        targets: TargetRetention,
    ) -> Result<Result<EntityNode, LoadoutError>, CatalogError> {
        let record = self
            .entities
            .forge()
            .record(want.record_index)
            .filter(|record| record.guid() == want.guid.get())
            .ok_or(crate::ExportAccountingError::ConflictingSourceDatum)?;
        let stop = || cancel.is_some_and(CancelToken::is_cancelled);
        let mut resolver = LoadoutResolver::with_entities(Arc::clone(&self.entities))
            .with_files(&self.files)
            .stopping_at_docked_vehicles();
        if matches!(targets, TargetRetention::RootSelectors) {
            resolver = resolver.retaining_root_targets();
        }
        if cancel.is_some() {
            resolver = resolver.with_stop(&stop);
        }
        if let Some(reader) = self.record_reader() {
            resolver = resolver.with_record_cache(reader);
        }
        let result = resolver.resolve(&record);
        catalog_query_session::checkpoint(cancel)?;
        Ok(result)
    }

    pub(super) fn configure_alignment<'read>(
        &'read self,
        alignment: DirectAlignment<'read>,
    ) -> DirectAlignment<'read> {
        match self.alignment_options.as_ref().zip(self.records.as_ref()) {
            Some((options, records)) => alignment.with_shared_inputs(options, records),
            None => alignment,
        }
    }

    pub(super) fn with_marker_reuse(
        mut self,
        provenance: ProvenanceMode,
        selection: LoadoutOwnerSelection<'_>,
    ) -> Self {
        if provenance == ProvenanceMode::MarkersOnly {
            self.complete_inspections = Some(CompleteInspections::new(self.entities.forge()));
            self.alignment_cache = Some(AlignmentCaches::new(matches!(
                selection,
                LoadoutOwnerSelection::Records(CatalogRecordSelection::All)
            )));
        }
        self
    }

    pub(super) fn record_reader(&self) -> Option<&dyn LoadoutRecordReader> {
        self.records
            .as_ref()
            .map(|records| records as &dyn LoadoutRecordReader)
    }
}
