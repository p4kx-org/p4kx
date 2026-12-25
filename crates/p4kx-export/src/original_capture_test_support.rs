// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::{
    Archive, DataForge, DataForgeEntry, DataForgeOrigin, InputScope, Language, ProvenanceMode,
    SourceInput, SourceUses,
};
use p4kx_testkit::{ArchiveBuilder, TestEntry};

use super::OriginalCatalogInput;
use crate::CatalogError;
use crate::catalog_origins::CatalogOrigins;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::texts::TextSources;

pub(crate) type TestResult<T = ()> = Result<T, Box<dyn Error>>;

pub(crate) fn corrupt_filename(bytes: &mut [u8], index: u32) -> TestResult {
    let forge = DataForge::open(bytes)?;
    forge.record(index).ok_or("the selected Record")?;
    let table = forge.record_table_span().ok_or("the Record table")?;
    let width = (table.end - table.start) / u64::try_from(forge.record_count())?;
    let start = usize::try_from(table.start + u64::from(index) * width)?;
    let offset = start + size_of::<u32>();
    bytes
        .get_mut(offset..offset + size_of::<u32>())
        .ok_or("the original filename offset")?
        .copy_from_slice(&u32::MAX.to_le_bytes());
    Ok(())
}

pub(crate) fn with_input(
    bytes: &[u8],
    check: impl FnOnce(&DataForge<'_>, &OriginalCatalogInput<'_, '_>) -> TestResult,
) -> TestResult {
    with_sources(bytes, &[], None, |forge, input, _| check(forge, input))
}

pub(crate) fn with_field_sources(
    bytes: &[u8],
    uses: SourceUses,
    check: impl FnOnce(&OriginalCatalogInput<'_, '_>) -> TestResult,
) -> TestResult {
    with_sources(bytes, &[], Some(uses), |_, input, _| check(input))
}

pub(crate) fn with_projection(
    bytes: &[u8],
    check: impl for<'source, 'context> FnOnce(
        &'source DataForge<'source>,
        &CatalogProjection<'context, 'source>,
    ) -> TestResult,
) -> TestResult {
    with_localized_projection(bytes, &[], check)
}

pub(crate) fn with_localized_projection(
    bytes: &[u8],
    languages: &[(Language, &[u8])],
    check: impl for<'source, 'context> FnOnce(
        &'source DataForge<'source>,
        &CatalogProjection<'context, 'source>,
    ) -> TestResult,
) -> TestResult {
    with_sources(bytes, languages, None, |forge, input, sources| {
        let texts = crate::texts::Texts::parse(sources)?;
        let text_registry = CatalogTextRegistry::default();
        let projection = CatalogProjection::new(&texts, input, &text_registry);
        check(forge, &projection)
    })
}

pub(crate) fn with_sources(
    bytes: &[u8],
    languages: &[(Language, &[u8])],
    uses: Option<SourceUses>,
    check: impl for<'context> FnOnce(
        &'context DataForge<'context>,
        &'context OriginalCatalogInput<'context, 'context>,
        &'context TextSources,
    ) -> TestResult,
) -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("original-input.p4k");
    let mut archive = ArchiveBuilder::new().entry(TestEntry::stored("Data\\Game2.dcb", bytes));
    for &(language, text) in languages {
        archive = archive.entry(TestEntry::stored(language.global_ini_path(), text));
    }
    archive.write_to(&path)?;
    let archive = Archive::open(path)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let texts = TextSources::read(&archive)?;
    let origins = match uses {
        Some(uses) => CatalogOrigins::for_archive_records_with_uses(&archive, &entry, uses)?,
        None => CatalogOrigins::new(&archive, &entry, &texts)?,
    };
    let input = OriginalCatalogInput::new(&forge, &origins);
    check(&forge, &input, &texts)
}

pub(crate) fn with_shared_inventory_inputs(
    bytes: &[u8],
    check: impl FnOnce(
        &DataForge<'_>,
        &OriginalCatalogInput<'_, '_>,
        &DataForge<'_>,
        &OriginalCatalogInput<'_, '_>,
    ) -> TestResult,
) -> TestResult {
    let folder = tempfile::tempdir()?;
    let first_path = folder.path().join("first.p4k");
    let second_path = folder.path().join("second.p4k");
    for path in [&first_path, &second_path] {
        ArchiveBuilder::new()
            .entry(TestEntry::stored("Data\\Game2.dcb", bytes))
            .write_to(path)?;
    }
    let first_archive = Archive::open(first_path)?;
    let second_archive = Archive::open(second_path)?;
    let first_entry = DataForgeEntry::read(&first_archive)?;
    let second_entry = DataForgeEntry::read(&second_archive)?;
    let first_forge = first_entry.open()?;
    let second_forge = second_entry.open()?;
    let first_texts = TextSources::read(&first_archive)?;
    let second_texts = TextSources::read(&second_archive)?;
    let first = CatalogOrigins::new(&first_archive, &first_entry, &first_texts)?;
    let mut second = CatalogOrigins::new(&second_archive, &second_entry, &second_texts)?;
    let DataForgeOrigin::Archive(origin) = second_entry.origin() else {
        return Err("second actual entry requires original Archive binding".into());
    };
    second.uses = first.uses.clone();
    second.dataforge = second
        .uses
        .observe(SourceInput::Archive(origin), InputScope::Payload)?;
    let first_input = OriginalCatalogInput::new(&first_forge, &first);
    let second_input = OriginalCatalogInput::new(&second_forge, &second);
    check(&first_forge, &first_input, &second_forge, &second_input)
}

/// Lends two genuine report inventories over one original Archive, Entry and Forge.
pub(crate) fn with_same_forge_reports(
    bytes: &[u8],
    check: impl for<'input> FnOnce(
        &'input DataForge<'input>,
        &'input OriginalCatalogInput<'input, 'input>,
        &'input OriginalCatalogInput<'input, 'input>,
    ) -> TestResult,
) -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("tag-relations.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", bytes))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let texts = TextSources::read(&archive)?;
    let first = CatalogOrigins::new(&archive, &entry, &texts)?;
    let second = CatalogOrigins::new(&archive, &entry, &texts)?;
    assert!(
        !first.uses.is_same_inventory(&second.uses),
        "two real reports over the identical Archive and Forge"
    );
    let first = OriginalCatalogInput::new(&forge, &first);
    let second = OriginalCatalogInput::new(&forge, &second);
    check(&forge, &first, &second)
}

/// Lends the admitted original Forge and Entry scopes without running catalog assembly.
pub(crate) fn with_archive_input(
    archive: &Archive,
    check: impl FnOnce(&DataForge<'_>, &OriginalCatalogInput<'_, '_>) -> TestResult,
) -> TestResult {
    with_archive_input_with_mode(archive, ProvenanceMode::Full, check)
}

pub(crate) fn with_archive_values(
    archive: &Archive,
    check: impl FnOnce(&OriginalCatalogInput<'_, '_>) -> Result<(), CatalogError>,
) -> Result<(), CatalogError> {
    use crate::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};

    let session =
        CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
    session
        .parsed(None)?
        .project(None, |archive, source, forge| {
            let origins = source.record_values(archive)?;
            check(&OriginalCatalogInput::new(forge, &origins))
        })
}

pub(crate) fn with_archive_input_with_mode(
    archive: &Archive,
    mode: ProvenanceMode,
    check: impl FnOnce(&DataForge<'_>, &OriginalCatalogInput<'_, '_>) -> TestResult,
) -> TestResult {
    let entry = DataForgeEntry::read(archive)?;
    let forge = entry.open()?;
    let texts = TextSources::read(archive)?;
    let origins = CatalogOrigins::new_with_provenance_mode(archive, &entry, &texts, mode)?;
    let input = OriginalCatalogInput::new(&forge, &origins);
    check(&forge, &input)
}

pub(crate) fn with_archive_projection<E: From<CatalogError>>(
    archive: &Archive,
    sources: &TextSources,
    inspect: impl for<'source, 'context> FnOnce(
        &'source DataForge<'source>,
        &CatalogProjection<'context, 'source>,
    ) -> Result<(), E>,
) -> Result<(), E> {
    with_archive_projection_in_mode(archive, sources, ProvenanceMode::Full, inspect)
}

pub(crate) fn with_archive_projection_in_mode<E: From<CatalogError>>(
    archive: &Archive,
    sources: &TextSources,
    mode: ProvenanceMode,
    inspect: impl for<'source, 'context> FnOnce(
        &'source DataForge<'source>,
        &CatalogProjection<'context, 'source>,
    ) -> Result<(), E>,
) -> Result<(), E> {
    let entry = DataForgeEntry::read(archive).map_err(CatalogError::Load)?;
    let forge = entry.open().map_err(CatalogError::DataForge)?;
    let origins = CatalogOrigins::new_with_provenance_mode(archive, &entry, sources, mode)?;
    let input = OriginalCatalogInput::new(&forge, &origins);
    let texts = crate::texts::Texts::parse(sources)?;
    let registry = CatalogTextRegistry::default();
    let projection = CatalogProjection::new(&texts, &input, &registry);
    inspect(&forge, &projection)
}
