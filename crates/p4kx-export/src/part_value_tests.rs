// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::EvidenceStatus;
use serde_json::{Value, json};

use super::{
    CancelToken, CatalogError, CatalogRecordSelection, ItemDefinitionSelection, Language,
    PartIndexEntry, TestResult, fixture, with_part_session, with_parts,
};
use crate::catalog_queries::part_index::PartValue;

fn fields<N>(index: u32, part: &PartIndexEntry<'_, N>, name: Option<&Value>) -> Value {
    json!([
        index,
        part.guid.to_string(),
        part.class_name,
        name,
        part.item_type,
        part.item_subtype,
        part.size,
        part.grade,
        part.tags,
        part.required_tags
    ])
}

fn checked(index: u32, part: &PartIndexEntry<'_>) -> Value {
    assert!(part.evidence.is_none(), "checked part at {index}");
    assert!(json!(part).get("evidence").is_none(), "checked row JSON");
    let name = part.name.map(|name| {
        let translations = name
            .translations()
            .value()
            .expect("translation table")
            .iter()
            .map(|(key, forms)| {
                (
                    key,
                    forms.source_text.value().zip(forms.display_text.value()),
                )
            })
            .collect::<BTreeMap<_, _>>();
        json!([name.id().value(), name.key().value(), translations])
    });
    fields(index, part, name.as_ref())
}

fn plain(index: u32, part: &PartValue<'_>) -> Value {
    assert!(matches!(part.evidence, Some(EvidenceStatus::Unassessed)));
    assert_eq!(json!(part)["evidence"], "unassessed", "part at {index}");
    let name = part.name.map(|name| {
        let translations = name
            .translations
            .iter()
            .map(|(key, forms)| {
                (
                    key,
                    forms
                        .as_ref()
                        .map(|text| (text.source_text, &text.display_text)),
                )
            })
            .collect::<BTreeMap<_, _>>();
        json!([name.id, name.key, translations])
    });
    fields(index, part, name.as_ref())
}

#[test]
fn values_preserve_selection_aliases_locales_and_checked_retries() -> TestResult {
    for languages in [
        &[][..],
        &[Language::German],
        &[Language::English, Language::German, Language::French],
    ] {
        with_parts(&fixture::database(), languages, |parsed| {
            let selection = ItemDefinitionSelection::RecordIndices(&[2, 1, 0, 3, 0, 55, 55]);
            let mut rows = Vec::new();
            let summary = parsed.values_only().visit_part_index::<CatalogError>(
                selection,
                None,
                |index, part| {
                    rows.push(plain(index, part));
                    Ok(())
                },
            )?;
            let mut expected = Vec::new();
            let control =
                parsed.visit_part_index::<CatalogError>(selection, None, |index, part| {
                    expected.push(checked(index, part));
                    Ok(())
                })?;
            assert_eq!(rows, expected, "all values including requested languages");
            assert_eq!(summary.owner_count, 3, "physical owners");
            assert!(matches!(summary.evidence, EvidenceStatus::Unassessed));
            assert_eq!(json!(summary)["evidence"], "unassessed", "part summary");
            assert_eq!(summary.owner_count, control.row_count(), "selection");
            assert_eq!(
                summary.missing_record_indices,
                control.missing_record_indices(),
                "missing requests"
            );
            assert!(
                !control.coverage().incomplete_fields.is_empty(),
                "checked coverage retained"
            );
            let physical = control.coverage();
            assert_eq!(
                summary.selection.unreadable_headers, physical.unreadable_headers,
                "headers"
            );
            assert_eq!(
                summary.selection.unreadable_bodies, physical.unreadable_bodies,
                "bodies"
            );
            assert_eq!(
                summary.selection.skipped_leftovers, physical.skipped_leftovers,
                "leftovers"
            );
            assert_eq!(
                json!(summary.availability),
                json!(control.availability()),
                "availability"
            );
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn unmatched_part_requests_report_unassessed_evidence() -> TestResult {
    with_parts(&fixture::database(), &[], |parsed| {
        let summary = parsed.values_only().visit_part_index(
            ItemDefinitionSelection::RecordIndices(&[u32::MAX]),
            None,
            |_, _| -> TestResult { Err("unexpected part".into()) },
        )?;
        assert_eq!(summary.owner_count, 0, "no matching parts");
        assert_eq!(summary.missing_record_indices, [u32::MAX]);
        assert_eq!(json!(summary)["evidence"], "unassessed", "empty summary");
        Ok(())
    })
}

#[test]
fn localized_scope_preserves_checked_and_plain_parts() -> TestResult {
    let languages = [Language::English, Language::German, Language::French];
    with_part_session(&fixture::database(), &languages, |session| {
        let selection = ItemDefinitionSelection::Records(CatalogRecordSelection::All);
        let mut expected = Vec::new();
        let baseline = session.parsed(None)?.visit_part_index::<CatalogError>(
            selection,
            None,
            |index, part| {
                expected.push(checked(index, part));
                Ok(())
            },
        )?;
        assert_eq!(expected.len(), 3);
        session.with_localized_queries(None, |parsed| -> TestResult {
            let mut rows = Vec::new();
            let plain_summary = parsed.values_only().visit_part_index::<CatalogError>(
                selection,
                None,
                |index, part| {
                    rows.push(plain(index, part));
                    Ok(())
                },
            )?;
            assert_eq!(rows, expected);
            assert_eq!(plain_summary.owner_count, baseline.owner_count());
            rows.clear();
            let summary =
                parsed.visit_part_index::<CatalogError>(selection, None, |index, part| {
                    rows.push(checked(index, part));
                    Ok(())
                })?;
            assert_eq!(rows, expected);
            assert_eq!(summary.coverage(), baseline.coverage());
            Ok(())
        })
    })
}

#[test]
fn cancellation_and_errors_stop_at_the_first_owner() -> TestResult {
    with_parts(&fixture::database(), &[], |parsed| {
        let selection = ItemDefinitionSelection::Records(CatalogRecordSelection::All);
        let cancel = CancelToken::new();
        let mut records = Vec::new();
        let result = parsed.values_only().visit_part_index::<CatalogError>(
            selection,
            Some(&cancel),
            |index, _| {
                records.push(index);
                cancel.cancel();
                Ok(())
            },
        );
        assert!(
            matches!(result, Err(CatalogError::Cancelled)),
            "no terminal success"
        );
        assert_eq!(records, [0], "no further projection");
        records.clear();
        let result =
            parsed
                .values_only()
                .visit_part_index(selection, None, |index, _| -> TestResult {
                    records.push(index);
                    Err("stop".into())
                });
        assert_eq!(
            result.expect_err("visitor error").to_string(),
            "stop",
            "original failure"
        );
        assert_eq!(records, [0], "no repeated callbacks");
        Ok(())
    })
}

#[test]
fn enum_and_pointer_declarations_preserve_first_attachment_selection() -> TestResult {
    use crate::options::CatalogStage;
    use crate::variants::observation::Observer;

    with_parts(
        &fixture::declaration_parts(),
        &[Language::English],
        |parsed| {
            let selection = ItemDefinitionSelection::Records(CatalogRecordSelection::All);
            let mut actual = Vec::new();
            let observer = Observer::default();
            let stage = CatalogStage::ProjectItemVariants;
            let _ = observer.phase(stage);
            let result = parsed.values_only().visit_part_index::<CatalogError>(
                selection,
                None,
                |index, part| {
                    let survey = observer.phase(stage).expect("started survey");
                    if index == 1 {
                        assert!(
                            part.name.is_some(),
                            "derived attachment retains its public name"
                        );
                    }
                    match index {
                        0 | 1 => assert_eq!(part.item_type, Some("FixtureType"), "declared enum"),
                        2 | 3 => assert!(
                            part.item_type.is_none() && part.name.is_none(),
                            "no substitute"
                        ),
                        _ => {
                            return Err(crate::ExportAccountingError::ConflictingSourceDatum.into());
                        }
                    }
                    assert_eq!(
                        survey.reads.walks,
                        usize::from(index == 1 || index == 3),
                        "fallback at {index}"
                    );
                    actual.push(plain(index, part));
                    Ok(())
                },
            )?;
            let mut expected = Vec::new();
            let control =
                parsed.visit_part_index::<CatalogError>(selection, None, |index, part| {
                    expected.push(checked(index, part));
                    Ok(())
                })?;
            assert_eq!(actual, expected, "nominal and derived attachment values");
            assert_eq!(result.owner_count, 4, "physical records");
            assert_eq!(
                json!(result.availability),
                json!(control.availability()),
                "availability"
            );
            Ok(())
        },
    )
}

#[test]
fn concurrent_and_nested_visits_do_not_change_evidence() -> TestResult {
    with_parts(&fixture::database(), &[Language::English], |parsed| {
        let selection = ItemDefinitionSelection::Records(CatalogRecordSelection::All);
        let control = || {
            parsed.visit_part_index::<CatalogError>(selection, None, |_, part| {
                assert!(part.name.is_some(), "checked names");
                Ok(())
            })
        };
        let (outer, summary) = std::thread::scope(|scope| {
            let other = scope.spawn(control);
            let result = parsed.values_only().visit_part_index::<CatalogError>(
                selection,
                None,
                |index, _| {
                    let nested = control()?;
                    assert!(
                        !nested.coverage().incomplete_fields.is_empty(),
                        "checked at {index}"
                    );
                    Ok(())
                },
            );
            (result, other.join().expect("checked worker"))
        });
        assert_eq!(
            outer?.owner_count,
            summary?.owner_count(),
            "independent selections"
        );
        Ok(())
    })
}
