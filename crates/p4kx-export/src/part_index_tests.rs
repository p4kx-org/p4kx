// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, Language};
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, GlobalIniBuilder, TestEntry};

use super::{EntityScope, PartIndex, PartIndexEntry};
use crate::CatalogError;
use crate::catalog_queries::equipment::ItemDefinitionSelection;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
    ResourceNumber,
};
use crate::reduced_basetool::item_definitions_fixture as fixture;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[path = "part_value_tests.rs"]
mod values;

#[test]
fn values_visits_skip_observations_for_ambiguous_part_declarations() -> TestResult {
    use crate::catalog_read::original::OriginalValueFact;

    with_parts(
        &fixture::declaration_parts(),
        &[Language::English],
        |parsed| {
            let selection = ItemDefinitionSelection::RecordIndices(&[1, 3]);
            let before = OriginalValueFact::observation_count();
            let visit = parsed.values_only().visit_part_index::<CatalogError>(
                selection,
                None,
                |_, _| Ok(()),
            )?;
            assert_eq!(visit.owner_count, 2, "both fallbacks");
            assert_eq!(
                OriginalValueFact::observation_count(),
                before,
                "no field observations"
            );
            let control =
                parsed.visit_part_index::<CatalogError>(selection, None, |_, _| Ok(()))?;
            assert_eq!(control.owner_count(), 2, "checked fallbacks");
            assert!(
                OriginalValueFact::observation_count() > before,
                "checked fields observed"
            );
            Ok(())
        },
    )
}

fn with_parts(
    database: &DataForgeBuilder,
    languages: &[Language],
    inspect: impl FnOnce(&ParsedCatalogQueries<'_>) -> TestResult,
) -> TestResult {
    with_part_session(database, languages, |session| {
        inspect(&session.parsed(None)?)
    })
}

fn with_part_session(
    database: &DataForgeBuilder,
    languages: &[Language],
    inspect: impl FnOnce(&CatalogQuerySession<'_>) -> TestResult,
) -> TestResult {
    let scratch = tempfile::tempdir()?;
    let path = scratch.path().join("Data.p4k");
    let english = GlobalIniBuilder::new()
        .text(fixture::SHARED_TEXT, "Part")
        .text(fixture::DISPLAY_NAME, "Sale")
        .text(fixture::SHORT_NAME, "Abbreviation")
        .text(fixture::DISPLAY_TYPE, "Type")
        .build();
    let german = GlobalIniBuilder::new()
        .text(fixture::SHARED_TEXT, "Teil")
        .build();
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .entry(TestEntry::stored(
            Language::English.global_ini_path(),
            english,
        ))
        .entry(TestEntry::stored(
            Language::German.global_ini_path(),
            german,
        ))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(languages),
        None,
    )?;
    inspect(&session)
}

fn display_name<'read>(part: &'read PartIndexEntry<'_>, language: Language) -> Option<&'read str> {
    let translation = part.name?.translations().value()?.get(language.code())?;
    Some(translation.display_text.value()?.as_ref())
}

fn check_fit(index: u32, part: &PartIndexEntry<'_>) {
    assert_eq!(part.item_type, Some("WeaponPersonal"), "attachment type");
    assert_eq!(part.item_subtype, Some("Rifle"), "attachment subtype");
    assert_eq!(part.tags, Some("fixture fit tags"), "unaltered tags");
    assert_eq!(
        part.required_tags,
        Some("fixture required tags"),
        "port conditions"
    );
    assert!(
        matches!(part.size, Some(ResourceNumber::UInt16 { value: 3 })),
        "original size"
    );
    let expected = if index == 0 { 2 } else { 5 };
    assert!(
        matches!(part.grade, Some(ResourceNumber::Int32 { value }) if *value == expected),
        "the second attachment cannot replace the first grade"
    );
    assert_eq!(
        display_name(part, Language::German),
        Some("Teil"),
        "requested name"
    );
    assert_eq!(
        display_name(part, Language::English),
        None,
        "no implicit English"
    );
}

#[test]
fn independent_parts_keep_aliases_and_the_first_physical_attachment() -> TestResult {
    with_parts(&fixture::database(), &[Language::German], |parsed| {
        let selection = ItemDefinitionSelection::RecordIndices(&[2, 1, 0, 3, 0, 55, 55]);
        let mut records = Vec::new();
        let mut aliases = Vec::new();
        let summary = parsed.visit_part_index(selection, None, |index, part| -> TestResult {
            records.push(index);
            if index == 1 {
                assert_eq!(
                    part.class_name,
                    Some("FixtureLowerGuid"),
                    "standalone purchase"
                );
                assert!(
                    part.item_type.is_none(),
                    "a purchase cannot supply a fit type"
                );
                assert_eq!(
                    part.name.and_then(|name| name.key().value()).copied(),
                    Some(format!("@{}", fixture::DISPLAY_NAME).as_str()),
                    "the standalone purchase retains its public name key"
                );
                return Ok(());
            }
            aliases.push(part.guid);
            check_fit(index, part);
            Ok(())
        })?;
        assert_eq!(records, [0, 1, 2], "physical Items only, each at most once");
        assert!(
            matches!(aliases.as_slice(), [left, right] if left == right),
            "both physical aliases"
        );
        assert_eq!(summary.owner_count(), 3, "all independent Items");
        assert_eq!(summary.row_count(), 3, "one part per Item");
        assert_eq!(
            summary.missing_record_indices(),
            [55],
            "missing requests remain distinct"
        );
        assert_eq!(
            summary.coverage().incomplete_fields,
            [1],
            "the partial Item remains visible"
        );
        Ok(())
    })
}

#[test]
fn unselected_manufacturer_storage_does_not_affect_part_fields() -> TestResult {
    with_parts(
        &fixture::authored_manufacturer(),
        &[Language::English],
        |parsed| {
            let selection =
                ItemDefinitionSelection::Records(CatalogRecordSelection::RecordIndex(0));
            let summary = parsed.visit_part_index::<CatalogError>(selection, None, |_, part| {
                assert_eq!(
                    display_name(part, Language::English),
                    Some("Part"),
                    "valid name retained"
                );
                Ok(())
            })?;
            assert!(
                summary.coverage().incomplete_fields.is_empty(),
                "the part has every requested field"
            );
            Ok(())
        },
    )
}

#[test]
fn unavailable_requested_name_does_not_inherit_another_language() -> TestResult {
    with_parts(
        &fixture::database(),
        &[Language::English, Language::French],
        |parsed| {
            let selection =
                ItemDefinitionSelection::Records(CatalogRecordSelection::RecordIndex(0));
            let summary = parsed.visit_part_index::<CatalogError>(selection, None, |_, part| {
                assert_eq!(
                    display_name(part, Language::English),
                    Some("Part"),
                    "original language"
                );
                assert_eq!(
                    display_name(part, Language::French),
                    None,
                    "no inferred translation"
                );
                Ok(())
            })?;
            assert_eq!(
                summary.coverage().incomplete_fields,
                [0],
                "missing requested language"
            );
            Ok(())
        },
    )
}

fn part_fields(entry: &PartIndexEntry<'_>) -> serde_json::Value {
    serde_json::json!([
        entry.guid.to_string(),
        entry.class_name,
        entry.name,
        entry.item_type,
        entry.item_subtype,
        entry.size,
        entry.grade,
        entry.tags,
        entry.required_tags,
    ])
}

#[test]
fn compact_parts_match_owned_snapshots_across_languages() -> TestResult {
    let languages = [Language::English, Language::German];
    with_parts(&fixture::database(), &languages, |parsed| {
        let selection = CatalogRecordSelection::All;
        let mut expected = Vec::new();
        let mut incomplete = Vec::new();
        let owned = parsed.visit_equipment_owners::<PartIndex, CatalogError>(
            selection,
            EntityScope::Items(None),
            None,
            |index, snapshot| {
                assert_eq!(
                    snapshot.requested_languages(),
                    languages,
                    "requested languages"
                );
                let entry = PartIndexEntry::read(snapshot.rows(), |id| snapshot.public_name(id))?;
                if !entry.complete(&languages) {
                    incomplete.push(index);
                }
                expected.push((index, part_fields(&entry)));
                Ok(())
            },
        )?;
        let mut actual = Vec::new();
        let compact = parsed.visit_part_index(
            ItemDefinitionSelection::Records(selection),
            None,
            |index, part| -> TestResult {
                actual.push((index, part_fields(part)));
                Ok(())
            },
        )?;
        assert_eq!(actual, expected, "ordered fields and translations");
        assert_eq!(
            serde_json::to_value(compact)?,
            serde_json::to_value(owned.with_incomplete_fields(incomplete))?,
            "availability, counts and coverage"
        );
        Ok(())
    })
}

#[test]
fn part_visitor_error_stops_before_another_owner() -> TestResult {
    with_parts(&fixture::database(), &[], |parsed| {
        let selection = ItemDefinitionSelection::Records(CatalogRecordSelection::All);
        let mut records = Vec::new();
        let result = parsed.visit_part_index(selection, None, |index, _| -> TestResult {
            records.push(index);
            Err("stop after one part".into())
        });
        let error = result.expect_err("the visitor error must reach the caller");
        assert_eq!(
            error.to_string(),
            "stop after one part",
            "original visitor error"
        );
        assert_eq!(records, [0], "no additional owners");
        Ok(())
    })
}

#[test]
fn cancelled_part_visit_stops_before_another_callback() -> TestResult {
    with_parts(&fixture::database(), &[], |parsed| {
        let cancel = CancelToken::new();
        let selection = ItemDefinitionSelection::Records(CatalogRecordSelection::All);
        let mut records = Vec::new();
        let result =
            parsed.visit_part_index::<CatalogError>(selection, Some(&cancel), |index, _| {
                records.push(index);
                cancel.cancel();
                Ok(())
            });
        assert!(
            matches!(result, Err(CatalogError::Cancelled)),
            "no terminal success after cancellation"
        );
        assert_eq!(records, [0], "no further projection after cancellation");
        Ok(())
    })
}

#[test]
fn index_projects_only_one_public_name_and_no_descriptions_per_owner() -> TestResult {
    with_parts(&fixture::database(), &[Language::English], |parsed| {
        let summary = parsed.visit_equipment_owners::<PartIndex, CatalogError>(
            CatalogRecordSelection::All,
            EntityScope::Items(None),
            None,
            |index, snapshot| {
                assert!(
                    snapshot.game_texts().is_empty(),
                    "no description or display type for owner {index}"
                );
                assert_eq!(
                    snapshot.public_names().len(),
                    1,
                    "only the selected name of owner {index}"
                );
                Ok(())
            },
        )?;
        assert_eq!(
            summary.owner_count(),
            3,
            "the check includes both aliases and the purchase"
        );
        Ok(())
    })
}
