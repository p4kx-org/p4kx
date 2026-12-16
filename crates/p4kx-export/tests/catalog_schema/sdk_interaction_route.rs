// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::borrow::Cow;
use std::time::UNIX_EPOCH;

use p4kx_export::CatalogOptions;
use p4kx_export::catalog_queries::equipment::interactions::{
    InteractionSnapshot, SharedInteraction,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, DataForgeEntry, Language, SourceLocation, SourceValueState};
use p4kx_testkit::{ArchiveBuilder, TestEntry};
use serde_json::Value;

use super::component_parity::marker_parity;
use super::{Route, TestResult};
use crate::sdk_fixture_catalogs::FixtureCatalogs;

#[path = "../it/catalog_inventory_interactions_fixture.rs"]
mod fixture;

pub(in super::super) const DATASET: &str = "/configurations/interactions";
const PRESETS: &str = "/configurations/interactionConditionPresets";

const LANGUAGES: &[Language] = &[Language::English];
const OWNER: u32 = 0;
const PRESET: u32 = 1;
const TAG: u32 = 2;
const DISPLAY: &str = "Fixture interaction";

pub(super) fn read() -> TestResult<[Route; 2]> {
    let (_folder, archive) = open()?;
    let entry = DataForgeEntry::read(&archive)?;
    let options = CatalogOptions::new(UNIX_EPOCH);
    let catalog = FixtureCatalogs::build(&archive, &entry, options)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(LANGUAGES),
        None,
    )?;
    let queries = session.parsed(None)?;
    let interactions = queries.with_interactions(
        CatalogRecordSelection::RecordIndex(OWNER),
        None,
        |snapshot| {
            check_table(&snapshot, &catalog)?;
            Route::queried_rows(DATASET, snapshot.rows(), None)
        },
    )??;
    let presets = queries.with_interaction_condition_presets(
        CatalogRecordSelection::RecordIndex(PRESET),
        None,
        |snapshot| {
            marker_parity(PRESETS, &snapshot, &catalog)?;
            Route::queried_rows(PRESETS, snapshot.rows(), None)
        },
    )??;
    Ok([interactions, presets])
}

fn check_table(snapshot: &InteractionSnapshot<'_>, catalog: &FixtureCatalogs) -> TestResult {
    marker_parity(DATASET, snapshot, catalog)?;
    let [row, machine] = snapshot.rows() else {
        return Err("expected two distinct interaction components on the selected owner".into());
    };
    for (component, ordinal) in [(row, 1), (machine, 2)] {
        assert_eq!(
            (
                component.owner().record_index().value(),
                component.owner().component_ordinal().value(),
                component
                    .source()
                    .source_type()
                    .origin()
                    .contains_encrypted_source(),
            ),
            (Some(&OWNER), Some(&ordinal), Some(true)),
            "the original component position and encrypted payload are preserved",
        );
    }
    assert!(
        machine.state_types().is_some() && machine.interactable().is_none(),
        "the second physical component exposes typed state machine fields"
    );
    let interactable = row
        .interactable()
        .and_then(|cell| cell.value())
        .ok_or("original interactable")?;
    let Some([first, empty, third]) = interactable
        .shared_interactions()
        .value()
        .map(Vec::as_slice)
    else {
        return Err("expected the three original shared-interaction slots".into());
    };
    assert_eq!(empty.state(), SourceValueState::Null, "original null slot");
    let interaction = first.value().ok_or("original shared interaction")?;
    check_conditions(interaction)?;
    check_conditions(third.value().ok_or("repeated shared interaction")?)?;
    check_tag(catalog, interaction)?;
    check_localization(snapshot, catalog, interaction)
}

fn check_conditions(interaction: &SharedInteraction<'_>) -> TestResult {
    let list = interaction
        .condition_list()
        .value()
        .ok_or("missing shared condition list")?;
    let Some([preset, dangling]) = list.preset_list().value().map(Vec::as_slice) else {
        return Err("expected two references on each interaction".into());
    };
    assert_eq!(
        preset.value().and_then(|link| link.resolved_index()),
        Some(PRESET),
        "both physical slots share one preset"
    );
    assert!(
        dangling
            .value()
            .is_some_and(|link| link.resolved_index().is_none()),
        "the unresolved link remains distinct from an absent reference"
    );
    assert_eq!(
        list.condition_params().value().map(Vec::len),
        Some(2),
        "both inline activation predicates are accessible alongside the preset"
    );
    assert_eq!(
        list.condition_to_hide_params().value().map(Vec::len),
        Some(0),
        "the authored hiding list is present and empty"
    );
    Ok(())
}

fn check_tag(catalog: &FixtureCatalogs, interaction: &SharedInteraction<'_>) -> TestResult {
    let Some([present, empty]) = interaction.query_tags().value().map(Vec::as_slice) else {
        return Err("expected the two original Tag slots".into());
    };
    assert_eq!(
        present.value().and_then(|link| link.resolved_index()),
        Some(TAG),
        "the authored query Tag reaches the exact independent physical header",
    );
    assert_eq!(
        empty.state(),
        SourceValueState::Null,
        "original null Tag slot"
    );
    let mut observed_owner = false;
    for row in 0..2 {
        for used in catalog.row_contributors(&format!("{DATASET}/rows/{row}"))? {
            if let SourceLocation::Subresource {
                namespace, indices, ..
            } = used?.location()
                && namespace == "dataforgeValue"
            {
                assert_eq!(
                    indices.first(),
                    Some(&u64::from(OWNER)),
                    "the interaction rows depend on the exact selected owner body",
                );
                observed_owner = true;
            }
        }
    }
    assert!(observed_owner, "the query reports original body evidence");
    Ok(())
}

fn check_localization(
    snapshot: &InteractionSnapshot<'_>,
    catalog: &FixtureCatalogs,
    interaction: &SharedInteraction<'_>,
) -> TestResult {
    assert_eq!(
        snapshot.available_languages(),
        LANGUAGES,
        "requested Locale is available"
    );
    let reference = interaction
        .display_name()
        .value()
        .ok_or("authored protected key")?;
    let text = snapshot
        .game_text(reference)
        .ok_or("registered protected text")?;
    assert_eq!(
        text.translations()
            .value()
            .and_then(|languages| languages.get("en"))
            .and_then(|forms| forms.source_text.value())
            .map(Cow::as_ref),
        Some(DISPLAY),
        "the typed reference resolves to the original English text",
    );
    let producer = catalog
        .markers
        .pointer("/texts/gameTexts")
        .and_then(Value::as_array)
        .ok_or("producer protected-text rows")?;
    let wire = serde_json::to_value(text)?;
    let index = producer
        .iter()
        .position(|row| row == &wire)
        .ok_or("the exact protected text and its markers in the producer")?;
    let path = format!("/texts/gameTexts/{index}");
    catalog.assert_row_sources(&path)?;
    let mut english = false;
    for used in catalog.row_contributors(&path)? {
        english |= matches!(
            used?.location(),
            SourceLocation::LocalizationLookup {
                language: Language::English,
                ..
            }
        );
    }
    assert!(
        english,
        "the Full Catalog references the original English lookup"
    );
    Ok(())
}

#[test]
fn one_physical_owner_matches_normal_catalog() -> TestResult {
    read().map(|_| ())
}

fn open() -> TestResult<(tempfile::TempDir, Archive)> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("interaction-fixture.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", fixture::database().build()).encrypted())
        .entry(TestEntry::stored(
            Language::English.global_ini_path(),
            format!("fixture_interaction={DISPLAY}\n").as_bytes(),
        ))
        .entry(TestEntry::stored(
            "Data/Libs/CosmoTools/LayerRecovery/LayerBackups.xml",
            b"<LayerBackups/>",
        ))
        .write_to(&path)?;
    Ok((
        folder,
        Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?,
    ))
}
