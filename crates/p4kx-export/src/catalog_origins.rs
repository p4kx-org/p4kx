// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::sync::Arc;

use p4kx_extraction::{
    Archive, CancelToken, DataForgeEntry, DataForgeOrigin, EvidenceMode, IniEncoding, InputScope,
    Language, ProvenanceMode, SourceInput, SourceScope, SourceUse, SourceUses,
};

use crate::CatalogError;
use crate::catalog_read::CatalogRecordContext;
use crate::catalog_read::original::{EntryFrame, HealthTextCapture};
use crate::texts::TextSources;

pub(crate) fn compact_record_use_batch(
    uses: &SourceUses,
    completed: usize,
    cancel: Option<&CancelToken>,
) -> Result<(), CatalogError> {
    const RECORDS_PER_BATCH: usize = 64;
    if completed.is_multiple_of(RECORDS_PER_BATCH) && uses.provenance_mode() == ProvenanceMode::Full
    {
        uses.compact_record_use_batch(|| crate::catalog_query_session::checkpoint(cancel))?;
    }
    Ok(())
}

/// Source scopes captured from the actual successfully read catalog inputs.
pub(crate) struct CatalogOrigins {
    pub(crate) uses: SourceUses,
    pub(crate) dataforge: SourceScope,
    health_texts: HealthTextCapture,
    entry_frame: Arc<EntryFrame>,
    locales: CatalogLocaleOrigins,
}

#[derive(Default)]
pub(crate) struct CatalogLocaleOrigins {
    scopes: BTreeMap<Language, CatalogLocaleInput>,
    directory: Option<SourceUse>,
    directory_complete: bool,
}

/// One original locale input and its recorded Entry-decoding contribution.
pub(crate) struct CatalogLocaleInput {
    scope: SourceScope,
    decoded: bool,
}

impl CatalogLocaleInput {
    pub(crate) const fn scope(&self) -> &SourceScope {
        &self.scope
    }

    pub(crate) const fn decoded(&self) -> bool {
        self.decoded
    }
}

impl CatalogOrigins {
    #[cfg(test)]
    pub(crate) fn new(
        archive: &Archive,
        entry: &DataForgeEntry,
        texts: &TextSources,
    ) -> Result<Self, CatalogError> {
        Self::new_with_provenance_mode(archive, entry, texts, ProvenanceMode::Full)
    }

    pub(crate) fn new_with_provenance_mode(
        archive: &Archive,
        entry: &DataForgeEntry,
        texts: &TextSources,
        provenance_mode: ProvenanceMode,
    ) -> Result<Self, CatalogError> {
        Self::from_inputs(
            archive,
            entry,
            Some(texts),
            SourceUses::with_provenance_mode(provenance_mode),
        )
    }

    pub(crate) fn for_text_values(
        archive: &Archive,
        entry: &DataForgeEntry,
        texts: &TextSources,
    ) -> Result<Self, CatalogError> {
        Self::from_inputs(
            archive,
            entry,
            Some(texts),
            SourceUses::for_field_projection(EvidenceMode::ValuesOnly),
        )
    }

    pub(crate) fn for_archive_records(
        archive: &Archive,
        entry: &DataForgeEntry,
    ) -> Result<Self, CatalogError> {
        Self::for_archive_records_with_provenance_mode(archive, entry, ProvenanceMode::Full)
    }

    pub(crate) fn for_archive_records_with_provenance_mode(
        archive: &Archive,
        entry: &DataForgeEntry,
        provenance_mode: ProvenanceMode,
    ) -> Result<Self, CatalogError> {
        Self::for_archive_records_with_uses(
            archive,
            entry,
            SourceUses::with_provenance_mode(provenance_mode),
        )
    }

    pub(crate) fn for_archive_records_with_uses(
        archive: &Archive,
        entry: &DataForgeEntry,
        uses: SourceUses,
    ) -> Result<Self, CatalogError> {
        if !entry.origin().matches_archive(archive) {
            return Err(CatalogError::SourceOriginMismatch);
        }
        Self::from_inputs(archive, entry, None, uses)
    }

    fn from_inputs(
        archive: &Archive,
        entry: &DataForgeEntry,
        texts: Option<&TextSources>,
        uses: SourceUses,
    ) -> Result<Self, CatalogError> {
        if matches!(entry.origin(), DataForgeOrigin::Archive(_))
            && !entry.origin().matches_archive(archive)
        {
            return Err(CatalogError::SourceOriginMismatch);
        }
        let input = match entry.origin() {
            DataForgeOrigin::Archive(origin) => SourceInput::Archive(origin),
            DataForgeOrigin::File(origin) => SourceInput::File(origin),
            _ => SourceInput::Unknown,
        };
        let dataforge = uses.observe(input, InputScope::Payload)?;
        let entry_frame = Arc::new(EntryFrame::new(archive, &uses));
        let mut origins = Self {
            uses,
            entry_frame,
            dataforge,
            locales: CatalogLocaleOrigins::default(),
            health_texts: HealthTextCapture::new(),
        };
        if let Some(texts) = texts {
            origins.attach_texts(archive, texts)?;
        }
        Ok(origins)
    }

    pub(crate) fn attach_texts(
        &mut self,
        archive: &Archive,
        texts: &TextSources,
    ) -> Result<(), CatalogError> {
        if !self.locales.scopes.is_empty() || self.locales.directory.is_some() {
            return Err(crate::ExportAccountingError::ConflictingSourceDatum.into());
        }
        self.locales = CatalogLocaleOrigins::read(archive, texts, &self.uses)?;
        Ok(())
    }

    pub(crate) const fn record(&self, record_index: u32) -> CatalogRecordContext<'_> {
        CatalogRecordContext::new(&self.uses, &self.dataforge, record_index)
    }

    pub(crate) const fn entry_frame(&self) -> &Arc<EntryFrame> {
        &self.entry_frame
    }

    pub(crate) const fn health_texts(&self) -> &HealthTextCapture {
        &self.health_texts
    }

    pub(crate) const fn locale_origins(&self) -> &CatalogLocaleOrigins {
        &self.locales
    }

    pub(crate) fn locale(&self, language: Language) -> Option<&CatalogLocaleInput> {
        self.locales.get(language)
    }

    pub(crate) const fn locale_directory(&self) -> Option<&SourceUse> {
        self.locales.directory()
    }

    pub(crate) const fn locale_directory_complete(&self) -> bool {
        self.locales.directory_complete()
    }
}

impl CatalogLocaleOrigins {
    pub(crate) fn read(
        archive: &Archive,
        texts: &TextSources,
        uses: &SourceUses,
    ) -> Result<Self, CatalogError> {
        let mut scopes = BTreeMap::new();
        for language in Language::ALL {
            if let Some(entry) = texts.entry(language) {
                let input = entry
                    .origin()
                    .map_or(SourceInput::Unknown, SourceInput::Archive);
                let text = entry.text();
                let decoded = text.is_lossy()
                    || matches!(
                        text.encoding(),
                        IniEncoding::Utf8Bom | IniEncoding::Utf16Le | IniEncoding::Utf16Be
                    );
                scopes.insert(
                    language,
                    CatalogLocaleInput {
                        scope: uses.observe(input, InputScope::Payload)?,
                        decoded,
                    },
                );
            }
        }
        let directory = if uses.evidence_mode() == EvidenceMode::Checked
            && scopes.len() < Language::ALL.len()
        {
            uses.observe_root_directory_paths(archive)?
        } else {
            None
        };
        let directory_complete =
            directory.is_some() && crate::export_archive_health::inventory(archive).is_none();
        Ok(Self {
            scopes,
            directory,
            directory_complete,
        })
    }

    pub(crate) fn get(&self, language: Language) -> Option<&CatalogLocaleInput> {
        self.scopes.get(&language)
    }

    pub(crate) const fn directory(&self) -> Option<&SourceUse> {
        self.directory.as_ref()
    }

    pub(crate) const fn directory_complete(&self) -> bool {
        self.directory_complete
    }
}

#[cfg(test)]
mod tests {
    use p4kx_extraction::{Archive, DataForgeEntry, EvidenceMode, Language};
    use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntry, TestRecord, TestStruct};

    use super::CatalogOrigins;
    use crate::build::original_input::test_support::TestResult;
    use crate::source_header;
    use crate::texts::TextSources;

    #[test]
    fn text_values_keep_normalized_names_without_directory_evidence() -> TestResult {
        let bytes = DataForgeBuilder::new()
            .version(8)
            .structure(TestStruct::new("Type"))
            .record(TestRecord::new(1, "Type", "Type.Name", "fixtures/name.xml"))
            .build();
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("names.p4k");
        ArchiveBuilder::new()
            .entry(TestEntry::stored("Data/Game2.dcb", bytes))
            .entry(TestEntry::stored(
                Language::English.global_ini_path(),
                b"name=Name",
            ))
            .write_to(&path)?;
        let archive = Archive::open(path)?;
        let entry = DataForgeEntry::read(&archive)?;
        let forge = entry.open()?;
        let tree = forge.record(0).ok_or("physical record")?.tree()?;
        let texts = TextSources::read(&archive)?;
        let checked = CatalogOrigins::new(&archive, &entry, &texts)?;
        let values = CatalogOrigins::for_text_values(&archive, &entry, &texts)?;
        assert!(
            checked.locale_directory().is_some(),
            "checked directory contribution"
        );
        assert!(
            values.locale_directory().is_none(),
            "no optional directory observation"
        );
        assert!(
            !values.locale_directory_complete(),
            "unassessed locale directory"
        );
        let original = source_header::class_name(&tree, &checked)?;
        let compact = source_header::class_name(&tree, &values)?;
        assert_eq!(
            original.value().copied(),
            Some("Name"),
            "type prefix removed"
        );
        assert_eq!(original.value(), compact.value(), "same class name");
        assert_eq!(
            original.origin().source_uses_refs().len(),
            2,
            "name and type"
        );
        assert_eq!(
            compact.origin().evidence_mode(),
            EvidenceMode::ValuesOnly,
            "unassessed class"
        );
        Ok(())
    }
}
