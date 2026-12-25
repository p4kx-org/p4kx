// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_export::catalog_queries::crafting::{self, BlueprintPoolDefinition};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use p4kx_extraction::{Archive, EvidenceStatus, Language, LocalizationSet};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestRecord, TestStruct, TestType, TestValue,
};
use serde_json::Value;

use super::{TestResult, canonical, visit_definition, wire_row};
use crate::canonical_header::wire::Wire;
use crate::commodity_v3_fixture::{self as common, DcbOrigin, text_row};
use crate::health_origin_assertions as proof;
use crate::sdk_fixture_catalogs::assert_marker_inventory;
use crate::sdk_marker_values;

const POOL_TYPE: &str = "BlueprintPoolRecord";
const DISPLAY_KEY: &str = "@pool_display";
const DISPLAY: &str = "Fixture Blueprint Pool";

fn named_pool_archive() -> TestResult<(tempfile::TempDir, Archive)> {
    let database = DataForgeBuilder::new()
        .structure(
            TestStruct::new(POOL_TYPE)
                .field("blueprintPoolDisplayName", TestType::Locale)
                .field("useFirstElementAsDisplayName", TestType::Bool),
        )
        .record(
            TestRecord::new(
                1,
                POOL_TYPE,
                "BlueprintPoolRecord.Fixture",
                "libs/foundry/records/crafting/blueprintrewards/fixture.xml",
            )
            .value("blueprintPoolDisplayName", TestValue::text(DISPLAY_KEY))
            .value("useFirstElementAsDisplayName", TestValue::Bool(true)),
        )
        .build();
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("pools.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database))
        .entry(TestEntry::stored(
            Language::English.global_ini_path(),
            format!("pool_display={DISPLAY}\n").into_bytes(),
        ))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    Ok((folder, archive))
}

#[test]
fn blueprint_pool_name_keeps_the_raw_key_and_supports_explicit_localization() -> TestResult {
    let (_folder, archive) = named_pool_archive()?;
    let catalog = canonical(&archive)?;
    crafting::with_pools(
        &archive,
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            assert_marker_inventory(snapshot.source_inventory());
            let [pool] = snapshot.rows() else {
                return Err("one named pool".into());
            };
            let index = pool
                .source()
                .record_index()
                .value()
                .copied()
                .ok_or("pool index")?;
            let produced = wire_row(
                &catalog,
                "/definitions/blueprintPools/rows",
                "/recordIndex/value",
                index,
            )?;
            visit_definition(pool, Wire::new(produced, snapshot.source_inventory()))?;
            verify_original_display_fields(pool);
            let reference = pool
                .blueprint_pool_display_name()
                .value()
                .ok_or("name reference")?;
            let key_row = snapshot.game_text(reference).ok_or("scoped key row")?;
            let key = key_row
                .key()
                .value()
                .copied()
                .ok_or("authored locale key")?;
            assert_eq!(key, DISPLAY_KEY, "the SDK retains the authored locale key");
            assert!(
                key_row
                    .translations()
                    .value()
                    .is_some_and(BTreeMap::is_empty),
                "the key-only route leaves translations empty"
            );
            verify_display_translation(&archive, &catalog, produced, key)
        },
    )??;
    Ok(())
}

fn verify_original_display_fields(pool: &BlueprintPoolDefinition<'_>) {
    assert_eq!(
        pool.use_first_element_as_display_name().value(),
        Some(&true),
        "the typed flag retains the authored value"
    );
    let original_names: Vec<_> = pool
        .additional_fields()
        .roots()
        .iter()
        .filter_map(|field| field.name().value().copied())
        .collect();
    assert!(
        original_names.contains(&"blueprintPoolDisplayName"),
        "the original pool name field is retained"
    );
    assert!(
        original_names.contains(&"useFirstElementAsDisplayName"),
        "the original display-name flag is retained"
    );
}

fn verify_display_translation(
    archive: &Archive,
    catalog: &Value,
    pool: &Value,
    key: &str,
) -> TestResult {
    let canonical_text = text_row(
        catalog,
        "gameTexts",
        pool.pointer("/blueprintPoolDisplayName/value")
            .ok_or("full name reference")?,
    )?;
    assert_eq!(
        canonical_text
            .pointer("/translations/value/en/displayText/value")
            .and_then(Value::as_str),
        Some(DISPLAY),
        "the full table resolves the same reference"
    );
    let languages = LocalizationSet::read(archive, &[Language::English])?;
    let index = languages.lookup_index()?;
    let lookup = index.lookup(key, Language::English, None)?;
    assert_eq!(
        lookup.lookup.text(),
        Some(DISPLAY),
        "explicit localization of the authored key"
    );
    Ok(())
}

#[test]
fn localized_pool_snapshot_matches_the_marker_text_table() -> TestResult {
    let (_folder, archive) = named_pool_archive()?;
    let mut catalog = canonical(&archive)?;
    proof::project_marker_tables(&mut catalog, &["/texts/gameTexts"])?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    session.with_localized_blueprint_pools(
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            assert_marker_inventory(snapshot.source_inventory());
            let [pool] = snapshot.rows() else {
                return Err("one named pool".into());
            };
            let reference = pool
                .blueprint_pool_display_name()
                .value()
                .ok_or("pool display name")?;
            let localized = snapshot.game_text(reference).ok_or("localized name")?;
            let canonical_text =
                text_row(&catalog, "gameTexts", &serde_json::to_value(reference)?)?;
            assert_eq!(
                &serde_json::to_value(localized)?,
                canonical_text,
                "the localized SDK row matches the catalog text row"
            );
            assert_eq!(
                canonical_text
                    .pointer("/translations/value/en/displayText/value")
                    .and_then(Value::as_str),
                Some(DISPLAY),
                "the catalog row contains the original English display text"
            );
            Ok(())
        },
    )??;
    Ok(())
}

#[test]
fn localized_pool_values_do_not_mix_locale_policies() -> TestResult {
    let (_folder, archive) = named_pool_archive()?;
    let languages = CatalogLanguageSelection::Selected(&[Language::English]);
    let session = CatalogQuerySession::open(&archive, languages, None)?;
    let all = CatalogRecordSelection::All;
    session.with_localized_queries(None, |parsed| -> TestResult {
        parsed.with_localized_blueprint_pools(all, None, |checked| -> TestResult {
            parsed.values_only().with_localized_blueprint_pools(
                all,
                None,
                |values| -> TestResult {
                    assert!(
                        matches!(values.evidence, EvidenceStatus::Unassessed),
                        "localized status"
                    );
                    sdk_marker_values::check(checked.rows(), &values.rows)?;
                    sdk_marker_values::check(checked.game_texts(), &values.game_texts)?;
                    let [row] = values.rows.as_slice() else {
                        return Err("one localized pool".into());
                    };
                    let name = row
                        .blueprint_pool_display_name()
                        .value()
                        .ok_or("protected key")?;
                    assert!(values.game_text(name).is_some(), "pool name resolves");
                    Ok(())
                },
            )?
        })??;
        parsed.with_blueprint_pools(all, None, |checked| -> TestResult {
            parsed
                .values_only()
                .with_blueprint_pools(all, None, |values| {
                    sdk_marker_values::check(checked.game_texts(), &values.game_texts)
                })?
        })?
    })?;
    Ok(())
}

#[test]
fn values_retain_alias_weights_and_number_tokens() -> TestResult {
    let (_folder, archive) = common::open(&super::database(), DcbOrigin::Encrypted)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let all = CatalogRecordSelection::All;
    let parsed = session.parsed(None)?;
    parsed.with_blueprint_pools(all, None, |checked| -> TestResult {
        parsed
            .values_only()
            .with_blueprint_pools(all, None, |values| -> TestResult {
                assert!(
                    matches!(values.evidence, EvidenceStatus::Unassessed),
                    "pool status"
                );
                sdk_marker_values::check(checked.rows(), &values.rows)?;
                sdk_marker_values::check(checked.weights(), &values.weights)
            })?
    })?
}
