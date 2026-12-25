// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::{Archive, CancelToken, EvidenceMode, EvidenceStatus, Guid, SourceValueState};
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry};
use serde::Serialize;

use super::{LooseDefinitionSnapshot, LooseDefinitionValues};
use crate::catalog_queries::climate::TerrainGuidLinkState;
use crate::catalog_queries::equipment::markers;
use crate::catalog_queries::planet_resources::LooseArchivePathState;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, DatasetAvailability,
    LooseDefinitionSelection as Selection, ParsedCatalogQueries,
};
use crate::catalog_read::original::EntryCapture;
use crate::{CatalogError, ExportDiagnosticCode};

#[path = "archive_terrain_values_tests.rs"]
mod archive_terrain;

type TestResult = Result<(), Box<dyn Error>>;

const OWNER: &str = "aaaaaaaa-0000-0000-0000-000000000001";
const SHADE: &str = "aaaaaaaa-0000-0000-0000-000000000002";
const ENTITY: &str = "00000000-0000-0000-0000-000000000010";
const PALETTE: &str = "libs/foundry/records/tintpalettes/brand/test/fixture";
const GEOMETRY: &str = "Data/Objects/Fixtures/rock.cgf";
const RESOURCE: &str = "Data/Libs/Planets/resources/fixture.resource";
const GEOLOGY: &str = "Data/Libs/Planets/geology_assets/owner.geoasset";

fn database() -> TestEntry {
    let forge = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .record(p4kx_testkit::tint_palette_record(
            7,
            "fixture",
            [[0; 3]; 3],
            [0; 3],
            [0; 3],
        ))
        .record(TestEntity::new(0x10, "Fixture", "entities/scitem/fixture.xml").record())
        .build();
    TestEntry::stored("Data/Game2.dcb", forge).encrypted()
}

fn with_archive(
    entries: impl IntoIterator<Item = TestEntry>,
    check: impl FnOnce(&Archive) -> TestResult,
) -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("planets.p4k");
    entries
        .into_iter()
        .fold(ArchiveBuilder::v2(), ArchiveBuilder::entry)
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    check(&archive)
}

fn with_inputs(
    entries: impl IntoIterator<Item = TestEntry>,
    check: impl FnOnce(&ParsedCatalogQueries<'_>) -> TestResult,
) -> TestResult {
    with_archive(std::iter::once(database()).chain(entries), |archive| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        check(&session.parsed(None)?)
    })
}

fn definitions() -> [TestEntry; 6] {
    let climate = format!(
        r#"{{"GUID":"{OWNER}","shadingClassGUID":"{SHADE}","subAssets":[{{"entityClass":"{ENTITY}","harvestableResource":"{OWNER}","geomPath":"{GEOMETRY}"}},null],"growthStageBuckets":[{{"shadeDensity":2.00}}]}}"#
    );
    let geology = format!(
        r#"{{"GUID":"{OWNER}","entityClass":"{ENTITY}","geomPath":"{GEOMETRY}","SunShadowMode":1,"SunShadowMode":null,"opaque":[0.100,null]}}"#
    );
    let fauna = format!(
        r#"{{"guid":"{OWNER}","entityClass":"{ENTITY}","needVerticalOffset":false,"slopeTolerance":-1.2300e+2}}"#
    );
    let resource = format!(
        r#"{{"guid":"{OWNER}","name":null,"bMinable":false,"tintPalettePath":"{PALETTE}"}}"#
    );
    [
        TestEntry::stored("Data/Libs/Planets/climate_assets/owner.climasset", climate),
        TestEntry::stored(
            "Data/Libs/Planets/shading_classes/owner.shadingclass",
            format!(r#"{{"GUID":"{SHADE}"}}"#),
        )
        .encrypted(),
        TestEntry::stored(GEOLOGY, geology),
        TestEntry::stored("Data/Libs/Planets/creatures/owner.creature", fauna),
        TestEntry::stored(RESOURCE, resource).encrypted(),
        TestEntry::stored(GEOMETRY, "unopened mesh").with_crc32c(0),
    ]
}

fn parity<Row: Serialize>(
    values: &LooseDefinitionValues<Row>,
    checked: &LooseDefinitionSnapshot<Row>,
) -> TestResult {
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "explicit opt-in"
    );
    assert!(
        matches!(values.availability, DatasetAvailability::Available),
        "eligible owner"
    );
    assert!(values.failed_entries.is_empty(), "all owners readable");
    assert_eq!(values.rows.len(), 1, "one selected owner");
    assert!(
        checked.is_selection_complete(),
        "checked coverage remains available"
    );
    markers::check(&checked.rows, &values.rows)
}

#[test]
fn values_keep_exact_rows_and_links_without_recording_optional_sources() -> TestResult {
    with_inputs(definitions(), |parsed| {
        let before = EntryCapture::optional_observation_count();
        let values = parsed.values_only();
        let geology = Selection::ArchivePath(GEOLOGY);
        let fauna = Selection::Guid(OWNER.parse()?);
        let rocks = values.read_geology_assets(geology, None)?;
        let creatures = values.read_creatures(fauna, None)?;
        let climates = values.read_climate_assets(Selection::All, None)?;
        let resources = values.read_planet_resources(Selection::All, None)?;
        assert_eq!(
            EntryCapture::optional_observation_count(),
            before,
            "no optional Entry observations"
        );
        let [resource] = resources.rows.as_slice() else {
            return Err("one resource".into());
        };
        assert_eq!(
            resource.name().state(),
            SourceValueState::Null,
            "authored null"
        );
        assert_eq!(
            resource.tint_palette().state(),
            Some(LooseArchivePathState::Resolved),
            "record target"
        );
        assert_eq!(
            resource.minable().origin().evidence_mode(),
            EvidenceMode::ValuesOnly,
            "nested field"
        );
        assert_eq!(
            resource.minable().origin().contains_encrypted_source(),
            None,
            "no encryption assertion"
        );
        parity(&rocks, &parsed.read_geology_assets(geology, None)?)?;
        parity(&creatures, &parsed.read_creatures(fauna, None)?)?;
        parity(
            &climates,
            &parsed.read_climate_assets(Selection::All, None)?,
        )?;
        parity(
            &resources,
            &parsed.read_planet_resources(Selection::All, None)?,
        )?;
        assert!(
            EntryCapture::optional_observation_count() > before,
            "checked reads still collect evidence"
        );
        Ok(())
    })
}

#[test]
fn incomplete_shading_survey_keeps_the_match_and_the_readable_owner() -> TestResult {
    let damaged = TestEntry::stored(
        "Data/Libs/Planets/shading_classes/damaged.shadingclass",
        "{",
    );
    with_inputs(definitions().into_iter().chain([damaged]), |parsed| {
        let values = parsed
            .values_only()
            .read_climate_assets(Selection::All, None)?;
        let checked = parsed.read_climate_assets(Selection::All, None)?;
        parity(&values, &checked)?;
        let [row] = values.rows.as_slice() else {
            return Err("one readable climate owner".into());
        };
        let links = row
            .appearance
            .shading_links
            .as_ref()
            .ok_or("shading links")?;
        assert_eq!(
            links.default.state.value(),
            Some(&TerrainGuidLinkState::Unavailable),
            "a damaged target prevents a unique result"
        );
        let [candidate] = links.default.candidates.as_slice() else {
            return Err("one matching shading candidate".into());
        };
        let guid = candidate.guid.value().ok_or("original shading GUID")?;
        assert_eq!(guid.get(), SHADE.parse::<Guid>()?, "matching target GUID");
        assert!(
            candidate.entry.value().is_some(),
            "original physical target"
        );
        assert!(
            row.issues
                .iter()
                .any(|issue| issue.field() == "shadingClassGUID"
                    && issue.code() == ExportDiagnosticCode::CatalogTargetUnavailable),
            "the unresolved link remains a field issue"
        );
        Ok(())
    })
}

fn resource_candidates() -> [TestEntry; 5] {
    let resource = |name: &str| format!(r#"{{"guid":"{OWNER}","name":"{name}"}}"#);
    [
        TestEntry::stored(RESOURCE, resource("first")),
        TestEntry::stored("Data/Libs/Planets/resources/broken.resource", "{"),
        TestEntry::stored("Data/Libs/Planets/resources/damaged.resource", "{}").with_crc32c(0),
        TestEntry::stored(
            "Data/Libs/Planets/resources/other.resource",
            format!(r#"{{"guid":"{SHADE}"}}"#),
        ),
        TestEntry::stored(
            "Data/Libs/Planets/resources/duplicate.resource",
            resource("last"),
        ),
    ]
}

#[test]
fn guid_candidates_keep_failures_and_duplicates_with_exact_entry_isolation() -> TestResult {
    with_inputs(resource_candidates(), |parsed| {
        let values = parsed.values_only();
        let selection = Selection::Guid(OWNER.parse()?);
        let resources = values.read_planet_resources(selection, None)?;
        let [first, last] = resources.rows.as_slice() else {
            return Err("two GUID matches".into());
        };
        assert_eq!(
            first.name().value().map(String::as_str),
            Some("first"),
            "first match"
        );
        assert_eq!(
            last.name().value().map(String::as_str),
            Some("last"),
            "last match"
        );
        let [malformed, damaged] = resources.failed_entries.as_slice() else {
            return Err("two undecidable candidates".into());
        };
        assert!(
            malformed.entry_index < damaged.entry_index,
            "directory order"
        );
        assert_eq!(
            malformed.code,
            ExportDiagnosticCode::MalformedSource,
            "broken JSON"
        );
        assert_eq!(
            damaged.code,
            ExportDiagnosticCode::SourceReadFailure,
            "checksum failure"
        );
        let retry = Selection::EntryIndex(damaged.entry_index);
        let failed = values.read_planet_resources(retry, None)?;
        assert_eq!(
            failed.failed_entries.as_slice(),
            std::slice::from_ref(damaged),
            "physical failure round-trip"
        );
        let checked = parsed.read_planet_resources(selection, None)?;
        assert!(
            !checked.is_selection_complete(),
            "failed candidates prevent proof"
        );
        markers::check(&checked.rows, &resources.rows)?;
        let one = Selection::EntryIndex(first.identity().entry_index());
        let exact = values.read_planet_resources(one, None)?;
        parity(&exact, &parsed.read_planet_resources(one, None)?)?;
        Ok(())
    })
}

#[test]
fn empty_scope_distinguishes_absence_from_cancellation() -> TestResult {
    with_inputs([], |parsed| {
        let values = parsed.values_only();
        let absent = values.read_geology_assets(Selection::All, None)?;
        assert!(
            matches!(absent.availability, DatasetAvailability::Absent),
            "no geology Entries"
        );
        let cancel = CancelToken::new();
        cancel.cancel();
        assert!(
            matches!(
                values.read_creatures(Selection::All, Some(&cancel)),
                Err(CatalogError::Cancelled)
            ),
            "cancelled scope"
        );
        Ok(())
    })
}
