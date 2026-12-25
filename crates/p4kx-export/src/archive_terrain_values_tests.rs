// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::{Archive, CancelToken, EvidenceMode, Guid};
use p4kx_testkit::{DataForgeBuilder, TestEntry, TestRecord, TestStruct};

use super::{ENTITY, GEOMETRY, OWNER, TestResult};
use crate::CatalogError;
use crate::catalog_queries::climate::{
    self, ClimateSubAsset, LooseArchivePathState, LooseRecordLink, PlanetClimateAsset,
};
use crate::catalog_queries::equipment::markers;
use crate::catalog_queries::{
    ArchiveValuesOnly, LooseDefinitionSelection as Selection, LooseDefinitionValues, creatures,
    planet_resources, terrain,
};
use crate::catalog_read::original::EntryCapture;

const UNLINKED: &str = "aaaaaaaa-0000-0000-0000-000000000003";

fn archive_parity(archive: &Archive, selection: Selection<'_>) -> TestResult {
    let before = EntryCapture::optional_observation_count();
    let values = ArchiveValuesOnly::new(archive);
    let rocks = values.read_geology_assets(selection, None)?;
    let fauna = values.read_creatures(selection, None)?;
    let climates = values.read_climate_assets(selection, None)?;
    let resources = values.read_planet_resources(selection, None)?;
    assert_eq!(
        EntryCapture::optional_observation_count(),
        before,
        "direct values skip optional Entry observations"
    );
    super::parity(
        &rocks,
        &terrain::read_geology_assets(archive, selection, None)?,
    )?;
    super::parity(
        &fauna,
        &creatures::read_creatures(archive, selection, None)?,
    )?;
    super::parity(
        &climates,
        &climate::read_climate_assets(archive, selection, None)?,
    )?;
    super::parity(
        &resources,
        &planet_resources::read_planet_resources(archive, selection, None)?,
    )?;
    assert!(
        EntryCapture::optional_observation_count() > before,
        "the Archive still supports checked reads"
    );
    Ok(())
}

#[test]
fn archive_terrain_values_keep_encrypted_record_targets() -> TestResult {
    let entries = std::iter::once(super::database()).chain(super::definitions());
    super::with_archive(entries, |archive| {
        archive_parity(archive, Selection::All)?;
        let selection = Selection::Guid(OWNER.parse()?);
        let climates = ArchiveValuesOnly::new(archive).read_climate_assets(selection, None)?;
        let asset = first_sub_asset(&climates.rows)?;
        assert_record(&asset.entity, ENTITY.parse()?, "EntityClassDefinition")
    })
}

#[test]
fn archive_terrain_values_require_dataforge_for_a_setup_record_alone() -> TestResult {
    const SETUP: &str = "00000000-0000-0000-0000-000000000007";
    let owner = || {
        TestEntry::stored(
            "Data/Libs/Planets/climate_assets/setup.climasset",
            format!(r#"{{"GUID":"{OWNER}","subAssets":[{{"harvestableSetupRecord":"{SETUP}"}}]}}"#),
        )
    };
    let selection = Selection::Guid(OWNER.parse()?);
    super::with_archive([owner()], |archive| {
        let result = ArchiveValuesOnly::new(archive).read_climate_assets(selection, None);
        requires_database(&result, "harvestable setup");
        Ok(())
    })?;
    let forge = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("HarvestableSetup"))
        .record(TestRecord::new(
            7,
            "HarvestableSetup",
            "Fixture",
            "fixtures/setup.xml",
        ))
        .build();
    let database = TestEntry::stored("Data/Game2.dcb", forge).encrypted();
    super::with_archive([owner(), database], |archive| {
        let climates = ArchiveValuesOnly::new(archive).read_climate_assets(selection, None)?;
        let asset = first_sub_asset(&climates.rows)?;
        assert_record(&asset.harvestable_setup, SETUP.parse()?, "HarvestableSetup")
    })
}

fn first_sub_asset(rows: &[PlanetClimateAsset]) -> Result<&ClimateSubAsset, Box<dyn Error>> {
    let [row] = rows else {
        return Err("one selected climate owner".into());
    };
    let slots = row
        .sub_assets
        .value()
        .ok_or("authored climate sub-assets")?;
    let first = slots.first().ok_or("first climate slot")?;
    first
        .value()
        .ok_or_else(|| "first climate sub-asset".into())
}

fn assert_record(link: &LooseRecordLink, guid: Guid, family: &str) -> TestResult {
    assert_eq!(
        link.state().value(),
        Some(&LooseArchivePathState::Resolved),
        "selected {family} record"
    );
    let [header] = link.candidates() else {
        return Err("one matching DataForge candidate".into());
    };
    let actual = header.guid().value().ok_or("candidate GUID")?;
    assert_eq!(actual.get(), guid, "original {family} GUID");
    assert_eq!(
        header.source_type().value().map(String::as_str),
        Some(family),
        "record family"
    );
    assert_eq!(
        header.guid().origin().evidence_mode(),
        EvidenceMode::ValuesOnly,
        "the encrypted Record header carries no source assessment"
    );
    Ok(())
}

#[test]
fn archive_terrain_values_open_only_selected_record_links() -> TestResult {
    let unlinked = [
        TestEntry::stored(
            "Data/Libs/Planets/climate_assets/local.climasset",
            format!(
                r#"{{"GUID":"{UNLINKED}","subAssets":[{{"harvestableSetupRecord":"invalid","harvestableResource":"{OWNER}"}}]}}"#
            ),
        ),
        TestEntry::stored(
            "Data/Libs/Planets/geology_assets/local.geoasset",
            format!(
                r#"{{"GUID":"{UNLINKED}","entityClass":"00000000-0000-0000-0000-000000000000","geomPath":"{GEOMETRY}"}}"#
            ),
        ),
        TestEntry::stored(
            "Data/Libs/Planets/creatures/local.creature",
            format!(r#"{{"guid":"{UNLINKED}","entityClass":null}}"#),
        ),
        TestEntry::stored(
            "Data/Libs/Planets/resources/local.resource",
            format!(r#"{{"guid":"{UNLINKED}","tintPalettePath":"Fixtures/Missing.data"}}"#),
        ),
    ];
    super::with_archive(
        super::definitions().into_iter().chain(unlinked),
        |archive| {
            archive_parity(archive, Selection::Guid(UNLINKED.parse()?))?;
            let values = ArchiveValuesOnly::new(archive);
            let selected = Selection::Guid(OWNER.parse()?);
            requires_database(
                &values.read_geology_assets(selected, None),
                "geology Entity",
            );
            requires_database(&values.read_creatures(selected, None), "creature Entity");
            requires_database(
                &values.read_climate_assets(selected, None),
                "climate Entity",
            );
            requires_database(
                &values.read_planet_resources(selected, None),
                "tint palette Record",
            );
            Ok(())
        },
    )
}

fn requires_database<Row>(result: &Result<LooseDefinitionValues<Row>, CatalogError>, target: &str) {
    assert!(
        matches!(result, Err(CatalogError::Load(_))),
        "the selected {target} requires DataForge"
    );
}

#[test]
fn archive_terrain_values_preserve_failed_candidates_and_cancellation() -> TestResult {
    super::with_archive(super::resource_candidates(), |archive| {
        let values = ArchiveValuesOnly::new(archive);
        let selected = Selection::Guid(OWNER.parse()?);
        let resources = values.read_planet_resources(selected, None)?;
        let checked = planet_resources::read_planet_resources(archive, selected, None)?;
        assert_eq!(resources.failed_entries.len(), 2, "both failed candidates");
        markers::check(&checked.rows, &resources.rows)?;
        for failure in &resources.failed_entries {
            let entry = Selection::EntryIndex(failure.entry_index);
            let retry = values.read_planet_resources(entry, None)?;
            assert_eq!(
                retry.failed_entries.as_slice(),
                std::slice::from_ref(failure),
                "exact retry"
            );
        }
        let cancel = CancelToken::new();
        cancel.cancel();
        assert!(
            matches!(
                values.read_creatures(Selection::All, Some(&cancel)),
                Err(CatalogError::Cancelled)
            ),
            "cancellation precedes an empty selection"
        );
        Ok(())
    })
}
