// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::io::{self, Write};

use p4kx_extraction::{Archive, ArchiveWatch, Language};
use p4kx_testkit::{real_archive_key, real_archive_path};
use serde_json::Value;

use super::SelectedTexts;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ContractSnapshot,
};

type TestResult = Result<(), Box<dyn Error>>;

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_contract_template_coverage() -> TestResult {
    p4kx_testkit::watchdog::start();
    let archive = Archive::open_with_key(real_archive_path()?, Some(real_archive_key()?))?;
    let watch = ArchiveWatch::new(&archive);
    let languages = [Language::English, Language::German];
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&languages),
        None,
    )?;
    session.parsed(None)?.with_contracts(
        CatalogRecordSelection::All,
        None,
        |input| -> TestResult {
            let scratch = tempfile::tempdir()?;
            let staged = super::stage(&input, scratch.path(), None, &mut SelectedTexts::default())?;
            assert!(!input.rows.is_empty(), "expected contract inventory");
            assert_eq!(staged.rows.len(), input.rows.len());
            assert_eq!(staged.titles.len(), input.rows.len());
            let serialized = serde_json::to_value(staged.rows)?;
            let rows = serialized["rows"].as_array().ok_or("contract rows")?;
            assert_eq!(rows.len(), input.rows.len());
            check_rows(rows, &input)
        },
    )??;
    watch.check()?;
    Ok(())
}

fn check_rows(rows: &[Value], input: &ContractSnapshot<'_>) -> TestResult {
    let mut selected = 0;
    let mut diagnosed = 0;
    for (row, source) in rows.iter().zip(&input.rows) {
        let facts = &source.base.facts.layered;
        let proof = facts.missing_template_defaults.as_deref();
        let sharing = proof.filter(|p| p.fields.includes_can_be_shared());
        let legality = proof.filter(|p| p.fields.includes_illegal());
        for (field, expected) in [("canBeShared", sharing), ("illegal", legality)] {
            let actual = row[field].get("diagnostic");
            if let Some(expected) = expected {
                let diagnostic = actual.ok_or("missing field diagnosis")?;
                assert_eq!(
                    diagnostic["targetGuid"]["value"],
                    serde_json::to_value(expected.target.guid)?
                );
                assert_eq!(row[field]["value"]["state"], "unreadable");
                assert_eq!(row[field]["layer"]["state"], "unreadable");
            } else {
                assert!(actual.is_none(), "unrelated field diagnosis");
            }
        }
        if let Some(proof) = proof {
            if let Some(title) = row.get("titleDiagnostic") {
                assert_eq!(row["title"]["state"], "unreadable");
                assert_eq!(
                    title["targetGuid"]["value"],
                    serde_json::to_value(proof.target.guid)?
                );
                diagnosed += 1;
            } else {
                assert_eq!(row["title"]["state"], "present");
                assert!(row["title"]["value"].is_string());
                selected += 1;
            }
        }
    }
    writeln!(
        io::stdout().lock(),
        "rows={} selectedTitle={selected} diagnosedTitle={diagnosed}",
        rows.len()
    )?;
    Ok(())
}
