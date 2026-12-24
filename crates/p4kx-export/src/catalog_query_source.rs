// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, DataForgeEntry, EvidenceMode, Language, ProvenanceMode, SourceUses,
};

use crate::CatalogError;
use crate::catalog_origins::CatalogOrigins;
use crate::texts::{QueryLocalization, TextSources, Texts};

#[derive(Clone, Copy)]
pub(crate) struct CatalogQuerySource<'query> {
    entry: &'query DataForgeEntry,
    provenance_mode: ProvenanceMode,
    localization: Option<&'query Texts<'query>>,
}

impl<'query> CatalogQuerySource<'query> {
    pub(crate) const fn markers(entry: &'query DataForgeEntry) -> Self {
        Self {
            entry,
            localization: None,
            provenance_mode: ProvenanceMode::MarkersOnly,
        }
    }

    #[cfg(test)]
    pub(crate) const fn full_for_test(entry: &'query DataForgeEntry) -> Self {
        Self {
            entry,
            localization: None,
            provenance_mode: ProvenanceMode::Full,
        }
    }

    pub(super) const fn with_localization(
        self,
        localization: Option<&'query Texts<'query>>,
    ) -> Self {
        Self {
            localization,
            ..self
        }
    }

    pub(crate) fn localization(
        self,
        archive: &Archive,
        languages: &[Language],
    ) -> Result<QueryLocalization<'query>, CatalogError> {
        QueryLocalization::read(self.localization, archive, languages)
    }

    pub(crate) const fn entry(self) -> &'query DataForgeEntry {
        self.entry
    }

    pub(crate) const fn provenance_mode(self) -> ProvenanceMode {
        self.provenance_mode
    }

    pub(crate) fn registry(self) -> SourceUses {
        SourceUses::with_provenance_mode(self.provenance_mode)
    }

    pub(crate) fn records(self, archive: &Archive) -> Result<CatalogOrigins, CatalogError> {
        CatalogOrigins::for_archive_records_with_provenance_mode(
            archive,
            self.entry,
            self.provenance_mode,
        )
    }

    pub(crate) fn record_values(self, archive: &Archive) -> Result<CatalogOrigins, CatalogError> {
        CatalogOrigins::for_archive_records_with_uses(
            archive,
            self.entry,
            SourceUses::for_field_projection(EvidenceMode::ValuesOnly),
        )
    }

    pub(crate) fn records_for(
        self,
        archive: &Archive,
        mode: EvidenceMode,
    ) -> Result<CatalogOrigins, CatalogError> {
        match mode {
            EvidenceMode::Checked => self.records(archive),
            EvidenceMode::ValuesOnly => self.record_values(archive),
        }
    }

    pub(crate) fn with_texts(
        self,
        archive: &Archive,
        texts: &TextSources,
    ) -> Result<CatalogOrigins, CatalogError> {
        CatalogOrigins::new_with_provenance_mode(archive, self.entry, texts, self.provenance_mode)
    }
}
