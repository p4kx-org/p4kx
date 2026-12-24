// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective access to the Catalog's localization Entry metadata.

use p4kx_extraction::{
    Archive, ArchiveWatch, Build, CancelToken, EvidenceMode, EvidenceStatus, LocalizationNote,
    SourceInventory, SourceUses,
};

use super::ArchiveValuesOnly;
use crate::CatalogError;
use crate::catalog_origins::CatalogLocaleOrigins;
use crate::catalog_query_session::{CatalogLanguageSelection, checkpoint};
use crate::catalog_text_contract::language_sources;
pub use crate::catalog_text_contract::{
    CatalogLanguagePolicy, CatalogLanguageSource, CatalogLanguageSources, SourceIniEncoding,
};
use crate::texts::{TextSources, Texts};

/// Returns the language policy shared by complete schema-v3 Catalogs.
#[must_use]
pub const fn catalog_language_policy() -> CatalogLanguagePolicy {
    CatalogLanguagePolicy::AVAILABLE_SUPPORTED
}

/// Observed localization Entries, including expected languages absent from the Archive.
#[non_exhaustive]
pub struct LanguageSourcesSnapshot<'source> {
    /// Exact Build identified by the Archive, when available.
    pub build: Option<&'source Build>,
    /// Canonical source rows for the requested language codes.
    pub sources: CatalogLanguageSources<'source>,
    /// Notes from opening and indexing the requested localization Entries.
    pub notes: Vec<LocalizationNote>,
    /// Empty source and use registries for marker-only language metadata.
    pub source_inventory: SourceInventory,
}

/// Supplies the Catalog's original localization Entry metadata without opening DataForge.
///
/// # Errors
/// Returns an input, Archive-change, source-evidence or cancellation error.
pub fn with_language_sources<T>(
    archive: &Archive,
    selection: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    inspect: impl FnOnce(LanguageSourcesSnapshot<'_>) -> T,
) -> Result<T, CatalogError> {
    read(
        archive,
        selection,
        cancel,
        EvidenceMode::Checked,
        |registry| registry.finish_with(|| checkpoint(cancel)),
        |sources, notes, source_inventory| {
            inspect(LanguageSourcesSnapshot {
                build: archive.build(),
                sources,
                notes,
                source_inventory,
            })
        },
    )
}

/// Selected localization metadata without field origins or coverage claims.
#[must_use]
#[non_exhaustive]
pub struct LanguageSourceValues<'source> {
    /// Build identified by the Archive, when available.
    pub build: Option<&'source Build>,
    /// Canonical source rows, including missing selected languages.
    pub sources: CatalogLanguageSources<'source>,
    /// Diagnostics from opening and indexing the selected Entries.
    pub notes: Vec<LocalizationNote>,
    /// Field origins and coverage were skipped.
    pub evidence: EvidenceStatus,
}

impl ArchiveValuesOnly<'_> {
    /// Supplies localization metadata without requiring DataForge.
    ///
    /// # Errors
    /// Returns input, Archive-change or cancellation errors.
    pub fn with_language_sources<T>(
        &self,
        selection: CatalogLanguageSelection<'_>,
        cancel: Option<&CancelToken>,
        inspect: impl FnOnce(LanguageSourceValues<'_>) -> T,
    ) -> Result<T, CatalogError> {
        read(
            self.archive,
            selection,
            cancel,
            EvidenceMode::ValuesOnly,
            |_| Ok(EvidenceStatus::Unassessed),
            |sources, notes, evidence| {
                inspect(LanguageSourceValues {
                    build: self.archive.build(),
                    sources,
                    notes,
                    evidence,
                })
            },
        )
    }
}

fn read<T, Receipt>(
    archive: &Archive,
    selection: CatalogLanguageSelection<'_>,
    cancel: Option<&CancelToken>,
    mode: EvidenceMode,
    finish: impl FnOnce(&SourceUses) -> Result<Receipt, CatalogError>,
    inspect: impl FnOnce(CatalogLanguageSources<'_>, Vec<LocalizationNote>, Receipt) -> T,
) -> Result<T, CatalogError> {
    checkpoint(cancel)?;
    let watch = ArchiveWatch::new(archive);
    watch.check()?;
    let languages = selection.canonical_languages();
    let inputs = TextSources::read_languages(archive, &languages);
    watch.check()?;
    let inputs = inputs?;
    checkpoint(cancel)?;
    let texts = Texts::parse(&inputs)?;
    let registry = SourceUses::for_field_projection(mode);
    let origins = match mode {
        EvidenceMode::Checked => CatalogLocaleOrigins::read(archive, &inputs, &registry)?,
        EvidenceMode::ValuesOnly => CatalogLocaleOrigins::default(),
    };
    let sources = language_sources(&texts, &registry, &origins, &languages)?;
    let receipt = finish(&registry)?;
    watch.check()?;
    checkpoint(cancel)?;
    let result = inspect(sources, texts.into_notes(), receipt);
    watch.check()?;
    checkpoint(cancel)?;
    Ok(result)
}
