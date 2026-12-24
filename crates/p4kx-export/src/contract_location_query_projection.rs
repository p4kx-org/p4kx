// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, Build, CancelToken, EvidenceStatus, ProvenanceMode, SourceUses, SourceValue,
};

use super::{
    ContractLocationOccurrence, ContractLocationSnapshot, ContractLocationValueOccurrence,
    ContractLocationValues,
};
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_queries::{
    CatalogRecordCoverage, DatasetAvailability, LocationQuery, ValueSelection,
};
use crate::catalog_query_session::{self, CatalogQuerySource};
use crate::catalog_v3::tag_catalog::dependent_origins::TagInputs;
use crate::guid_text::CatalogGuid;
use crate::{CatalogError, CatalogReadFailure};

pub(super) struct OwnerData<'source, Occurrence> {
    pub(super) build: Option<Build>,
    pub(super) availability: DatasetAvailability,
    pub(super) record_index: u32,
    pub(super) owner_guid: Option<CatalogGuid>,
    pub(super) rows: Vec<LocationQuery>,
    pub(super) occurrences: Vec<Occurrence>,
    pub(super) coverage: CatalogRecordCoverage,
    pub(super) failures: Vec<CatalogReadFailure<'source>>,
    pub(super) tag_ancestry_surveyed: bool,
}

pub(super) trait Projection<'source>: Sized {
    type Occurrence;

    fn origins(
        entry: CatalogQuerySource<'_>,
        archive: &Archive,
    ) -> Result<CatalogOrigins, CatalogError>;

    fn occurrence(
        value_ordinal: u64,
        query_guid: CatalogGuid,
        inputs: TagInputs,
        uses: &SourceUses,
    ) -> Result<Self::Occurrence, CatalogError>;

    fn ordinal(row: &Self::Occurrence) -> u64;

    fn finish(
        data: OwnerData<'source, Self::Occurrence>,
        uses: &SourceUses,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, CatalogError>;
}

impl<'source> Projection<'source> for ContractLocationSnapshot<'source> {
    type Occurrence = ContractLocationOccurrence;

    fn origins(
        entry: CatalogQuerySource<'_>,
        archive: &Archive,
    ) -> Result<CatalogOrigins, CatalogError> {
        entry.records(archive)
    }

    fn occurrence(
        value_ordinal: u64,
        query_guid: CatalogGuid,
        inputs: TagInputs,
        uses: &SourceUses,
    ) -> Result<Self::Occurrence, CatalogError> {
        let key = inputs.bind(SourceValue::Present(query_guid), uses)?;
        Ok(ContractLocationOccurrence {
            value_ordinal,
            query_guid: key.sourced()?.into_owned(),
        })
    }

    fn ordinal(row: &Self::Occurrence) -> u64 {
        row.value_ordinal
    }

    fn finish(
        data: OwnerData<'source, Self::Occurrence>,
        uses: &SourceUses,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, CatalogError> {
        // Finishing a shared registry seals it against later owners.
        let source_inventory = if uses.provenance_mode() == ProvenanceMode::MarkersOnly {
            uses.freeze()?
        } else {
            uses.finish_with(|| catalog_query_session::checkpoint(cancel))?
        };
        catalog_query_session::checkpoint(cancel)?;
        Ok(Self {
            build: data.build,
            availability: data.availability,
            record_index: data.record_index,
            owner_guid: data.owner_guid,
            rows: data.rows,
            occurrences: data.occurrences,
            coverage: data.coverage,
            failures: data.failures,
            tag_ancestry_surveyed: data.tag_ancestry_surveyed,
            source_inventory,
        })
    }
}

impl<'source> Projection<'source> for ContractLocationValues<'source> {
    type Occurrence = ContractLocationValueOccurrence;

    fn origins(
        entry: CatalogQuerySource<'_>,
        archive: &Archive,
    ) -> Result<CatalogOrigins, CatalogError> {
        entry.record_values(archive)
    }

    fn occurrence(
        value_ordinal: u64,
        query_guid: CatalogGuid,
        _: TagInputs,
        _: &SourceUses,
    ) -> Result<Self::Occurrence, CatalogError> {
        Ok(ContractLocationValueOccurrence {
            value_ordinal,
            query_guid,
        })
    }

    fn ordinal(row: &Self::Occurrence) -> u64 {
        row.value_ordinal
    }

    fn finish(
        data: OwnerData<'source, Self::Occurrence>,
        _: &SourceUses,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, CatalogError> {
        catalog_query_session::checkpoint(cancel)?;
        Ok(Self {
            build: data.build,
            availability: data.availability,
            record_index: data.record_index,
            owner_guid: data.owner_guid,
            rows: data.rows,
            occurrences: data.occurrences,
            selection: ValueSelection::physical(data.coverage),
            failures: data.failures,
            tag_ancestry_surveyed: data.tag_ancestry_surveyed,
            evidence: EvidenceStatus::Unassessed,
        })
    }
}
