// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::{Arc, Mutex, Weak};

use p4kx_extraction::{Archive, DataForgeEntry, Language, ProvenanceMode, SourceUses};

use crate::CatalogError;
use crate::catalog_origins::CatalogOrigins;
use crate::export_evidence_lock;
use crate::texts::TextSources;

pub(super) struct ActiveLanguages<'archive> {
    archive: &'archive Archive,
    sources: Mutex<Weak<TextSources>>,
}

impl<'archive> ActiveLanguages<'archive> {
    pub(super) const fn new(archive: &'archive Archive) -> Self {
        Self {
            archive,
            sources: Mutex::new(Weak::new()),
        }
    }

    pub(super) fn read(&self, languages: &[Language]) -> Result<Arc<TextSources>, CatalogError> {
        if let Some(active) = export_evidence_lock::lock(&self.sources)?.upgrade()
            && active.matches(languages)
        {
            return Ok(active);
        }
        // Archive reads can run other tasks on this pool. Never hold the lock across a read.
        let loaded = Arc::new(TextSources::read_languages(self.archive, languages)?);
        let mut slot = export_evidence_lock::lock(&self.sources)?;
        if let Some(active) = slot.upgrade() {
            if active.matches(languages) {
                return Ok(active);
            }
        } else {
            *slot = Arc::downgrade(&loaded);
        }
        Ok(loaded)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct CatalogQuerySource<'query> {
    entry: &'query DataForgeEntry,
    provenance_mode: ProvenanceMode,
    active_languages: Option<&'query ActiveLanguages<'query>>,
}

impl<'query> CatalogQuerySource<'query> {
    pub(crate) const fn markers(entry: &'query DataForgeEntry) -> Self {
        Self {
            entry,
            provenance_mode: ProvenanceMode::MarkersOnly,
            active_languages: None,
        }
    }

    #[cfg(test)]
    pub(crate) const fn full_for_test(entry: &'query DataForgeEntry) -> Self {
        Self {
            entry,
            provenance_mode: ProvenanceMode::Full,
            active_languages: None,
        }
    }

    pub(super) const fn with_languages(mut self, active: &'query ActiveLanguages<'query>) -> Self {
        self.active_languages = Some(active);
        self
    }

    pub(crate) fn read_languages(
        self,
        archive: &Archive,
        languages: &[Language],
    ) -> Result<Arc<TextSources>, CatalogError> {
        if let Some(active) = self.active_languages
            && std::ptr::eq(archive, active.archive)
            && !languages.is_empty()
        {
            return active.read(languages);
        }
        TextSources::read_languages(archive, languages).map(Arc::new)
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

    pub(crate) fn with_texts(
        self,
        archive: &Archive,
        texts: &TextSources,
    ) -> Result<CatalogOrigins, CatalogError> {
        CatalogOrigins::new_with_provenance_mode(archive, self.entry, texts, self.provenance_mode)
    }
}
