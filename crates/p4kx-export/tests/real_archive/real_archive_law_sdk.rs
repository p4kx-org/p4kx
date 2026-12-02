// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::law::{LawFamily, LawSnapshot};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, ArchiveWatch, DataForgeEntry};

use crate::real_archive_catalog_table_parity::{
    Origins, Table, TestResult, require_marker_inventory, verify_tables,
};
use crate::real_archive_verification::print_line;

#[path = "real_archive_law_sdk_original.rs"]
mod original;
use original::{FAMILIES, OriginalLaws};

#[path = "real_archive_law_sdk_producer.rs"]
mod producer;
use producer::LawProducer;

#[path = "../catalog_schema/sdk_law_fixture.rs"]
mod fixture;

const BUILD: &str = "P4KX_LAW_SDK_BUILD";

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_law_sdk_matches_original_physical_definitions() -> TestResult {
    let path = p4kx_testkit::real_archive_path().map_err(|_| "configure the original Archive")?;
    let key = p4kx_testkit::real_archive_key().map_err(|_| "configure the original Archive key")?;
    let archive =
        Archive::open_with_key(path, Some(key)).map_err(|_| "open the original Archive")?;
    inspect_laws(&archive, |_, counts| {
        print_line(&format!(
            "installed law SDK source coverage: family rows={counts:?}"
        ));
        Ok(())
    })
}

#[test]
#[ignore = "completed normal installed Catalog: set P4KX_DATA_P4K and P4KX_CATALOG_MEASUREMENT_DIR"]
fn installed_law_sdk_matches_the_same_complete_catalog() -> TestResult {
    let parity = verify_tables(table_paths(), capture_sdk)?;
    print_line(&format!(
        "complete law SDK parity: family rows={:?} sourceUses={} physicalSources={}",
        parity.rows, parity.source_uses, parity.physical_sources,
    ));
    Ok(())
}

pub(super) fn table_paths() -> [&'static str; 4] {
    FAMILIES.map(|family| family.path)
}

pub(super) fn capture_sdk(archive: &Archive, origins: &mut Origins) -> TestResult<[Table; 4]> {
    inspect_laws(archive, |producer, _| producer.capture_tables(origins))
}

fn inspect_laws<T>(
    archive: &Archive,
    inspect: impl FnOnce(&LawProducer, [usize; 4]) -> TestResult<T>,
) -> TestResult<T> {
    let expected = std::env::var(BUILD)?;
    if archive
        .build()
        .is_none_or(|build| build.change_number() != expected)
    {
        return Err("Archive does not match the selected law SDK Build receipt".into());
    }
    verify_original_and_sdk(archive, inspect)
}

fn verify_original_and_sdk<T>(
    archive: &Archive,
    inspect: impl FnOnce(&LawProducer, [usize; 4]) -> TestResult<T>,
) -> TestResult<T> {
    let watch = ArchiveWatch::new(archive);
    watch.check()?;
    let entry =
        DataForgeEntry::read(archive).map_err(|_| "read the original law DataForge Entry")?;
    let forge = entry
        .open()
        .map_err(|_| "open the original law DataForge")?;
    let original = OriginalLaws::read(&forge, &watch)?;
    let producer = LawProducer::read(archive, &entry, original.filters()?)?;
    let counts = original.verify(&producer, &forge, entry.origin(), &watch)?;
    let session = CatalogQuerySession::from_entry(
        archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    let parsed = session.parsed(None)?;
    verify_known_absence(archive, &parsed, &original)?;
    parsed.with_law(LawFamily::All, CatalogRecordSelection::All, None, |sdk| {
        verify_health(archive, &sdk)?;
        producer.compare_markers(&sdk)
    })??;
    let result = inspect(&producer, counts);
    watch.check()?;
    result
}

fn verify_known_absence(
    archive: &Archive,
    parsed: &ParsedCatalogQueries<'_>,
    original: &OriginalLaws<'_>,
) -> TestResult {
    parsed.with_law(
        LawFamily::All,
        CatalogRecordSelection::RecordIndex(u32::MAX),
        None,
        |sdk| {
            verify_health(archive, &sdk)?;
            if !sdk.available_languages.is_empty()
                || !sdk.public_names.is_empty()
                || !sdk.game_texts.is_empty()
            {
                return Err("proven empty Record selection opened unrelated locale rows".into());
            }
            original.verify_absence(&sdk)
        },
    )?
}

fn verify_health(archive: &Archive, sdk: &LawSnapshot<'_>) -> TestResult {
    if sdk.build.as_ref() != archive.build() {
        return Err("law SDK snapshot came from a different Build".into());
    }
    require_marker_inventory(&sdk.source_inventory)?;
    let coverage = &sdk.coverage;
    if !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
        || !coverage.incomplete_fields.is_empty()
        || coverage.skipped_leftovers != 0
    {
        return Err(format!(
            "law SDK coverage diagnostics: headers={} bodies={} incompleteFields={} leftovers={}",
            coverage.unreadable_headers.len(),
            coverage.unreadable_bodies.len(),
            coverage.incomplete_fields.len(),
            coverage.skipped_leftovers,
        )
        .into());
    }
    Ok(())
}

#[test]
fn law_marker_queries_match_scoped_full_writer_for_physical_records_and_texts() -> TestResult {
    use fixture::FixtureMode;

    for (mode, infractions) in [
        (FixtureMode::Canonical, 1),
        (FixtureMode::PhysicalAliases, 2),
    ] {
        let (_folder, archive) = fixture::archive(mode)?;
        verify_original_and_sdk(&archive, |producer, counts| {
            assert_eq!(
                counts,
                [infractions, 1, 1, 1],
                "the scoped producer retains the physical families and aliases"
            );
            let mut origins = Origins::default();
            producer.capture_tables(&mut origins)?;
            assert!(
                origins.contributing_counts().0 > 0,
                "the full producer retains original selected law references"
            );
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn law_marker_witness_reads_security_from_its_own_original_folder() -> TestResult {
    use p4kx_testkit::{
        ArchiveBuilder, DataForgeBuilder, TestEntry, TestRecord, TestStruct, TestType, TestValue,
    };

    let folder = tempfile::tempdir()?;
    let path = folder.path().join("split-law.p4k");
    let forge = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("InfractionDefinition"))
        .structure(
            TestStruct::new("SecurityNetworkManifest").field("isNeutralTerritory", TestType::Bool),
        )
        .record(TestRecord::new(
            1,
            "InfractionDefinition",
            "FixtureInfraction",
            "fixture/law/infraction.xml",
        ))
        .record(
            TestRecord::new(
                2,
                "SecurityNetworkManifest",
                "FixtureSecurity",
                "fixture/security/manifest.xml",
            )
            .value("isNeutralTerritory", TestValue::Bool(true)),
        );
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", forge.build()))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    verify_original_and_sdk(&archive, |_, counts| {
        assert_eq!(
            counts,
            [1, 0, 0, 1],
            "the independent folders preserve both presence and declared absence"
        );
        Ok(())
    })
}
