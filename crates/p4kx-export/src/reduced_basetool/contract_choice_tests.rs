// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::Value;

use super::{ReducedError, SelectedTexts, TestResult, assertions, contracts, fixture};
use crate::catalog_queries::CatalogRecordSelection;

#[test]
fn missing_template_defaults_keep_the_selected_title_and_its_translations() -> TestResult {
    for flags in [&[("Illegal", false)][..], &[("CanBeShared", true)], &[]] {
        verify_defaults(flags)?;
    }
    Ok(())
}

fn verify_defaults(flags: &[(&str, bool)]) -> TestResult {
    let scratch = tempfile::tempdir()?;
    let archive = fixture::archive_with_title_and_missing_template(scratch.path(), flags)?;
    fixture::session(&archive)?.parsed(None)?.with_contracts(
        CatalogRecordSelection::All,
        None,
        |mut input| -> TestResult {
            let mut texts = SelectedTexts::default();
            let staged = contracts::stage(&input, scratch.path(), None, &mut texts)?;
            let contracts = serde_json::to_value(staged.rows)?;
            let titles = serde_json::to_value(staged.titles)?;
            let index = input
                .rows
                .iter()
                .position(|row| row.base.source.record_index() == 1)
                .ok_or("missing contract with a dangling template")?;
            let row = &contracts["rows"][index];
            let title = &titles["rows"][index];
            assert_eq!(row["source"], title["contract"]);
            assert_eq!(row["title"], title["title"]["key"]);
            assert_eq!(row["title"]["state"], "present");
            assert!(row.get("titleDiagnostic").is_none());
            assert!(title.get("titleDiagnostic").is_none());
            assertions::check_text(
                title,
                "title",
                &serde_json::to_value(texts)?,
                "Parent title",
                Some("Auftrag"),
                "fixture_title",
            )?;
            let facts = &mut input
                .rows
                .get_mut(index)
                .ok_or("contract")?
                .base
                .facts
                .layered;
            for (name, original) in [
                ("canBeShared", &facts.can_be_shared),
                ("illegal", &facts.illegal),
            ] {
                if let Some((_, selected)) = flags
                    .iter()
                    .find(|(flag, _)| flag.eq_ignore_ascii_case(name))
                {
                    assert_eq!(row[name]["value"]["value"], *selected);
                    assert!(row[name].get("diagnostic").is_none());
                } else {
                    verify_missing(&row[name], &serde_json::to_value(original)?);
                }
            }
            facts.missing_template_defaults = None;
            assert!(matches!(
                contracts::stage(&input, scratch.path(), None, &mut SelectedTexts::default()),
                Err(ReducedError::IncompleteScope(contracts::PATH))
            ));
            Ok(())
        },
    )??;
    Ok(())
}

fn verify_missing(choice: &Value, canonical: &Value) {
    assert_eq!(
        choice["diagnostic"],
        assertions::missing_template_diagnostic()
    );
    for member in ["value", "layer"] {
        assert_eq!(choice[member]["state"], "unreadable");
        assert_eq!(choice[member]["value"], Value::Null);
        assert_eq!(
            choice[member], canonical[member],
            "retain the {member} marker"
        );
    }
}

#[test]
fn rejects_a_different_missing_target_for_title_and_defaults() -> TestResult {
    let scratch = tempfile::tempdir()?;
    let archive = fixture::archive_with_missing_template_defaults(scratch.path())?;
    fixture::session(&archive)?.parsed(None)?.with_contracts(
        CatalogRecordSelection::All,
        None,
        |mut input| -> TestResult {
            let row = input
                .rows
                .iter_mut()
                .find(|row| row.base.source.record_index() == 1)
                .ok_or("missing contract with a dangling template")?;
            let proof = row
                .base
                .facts
                .layered
                .missing_template_defaults
                .as_deref_mut()
                .ok_or("missing proof")?;
            proof.target.guid = row.base.record_guid;
            assert!(matches!(
                contracts::stage(&input, scratch.path(), None, &mut SelectedTexts::default()),
                Err(ReducedError::IncompleteScope(contracts::PATH))
            ));
            Ok(())
        },
    )??;
    Ok(())
}
