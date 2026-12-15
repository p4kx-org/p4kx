// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::Archive;
use serde_json::Value;

use super::collect;
use crate::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};

type TestResult = Result<(), Box<dyn Error>>;

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_reduced_beam_ranges_match_their_source_cells() -> TestResult {
    use std::io::{self, Write};

    use p4kx_extraction::ArchiveWatch;
    use p4kx_testkit::{real_archive_path, watchdog};

    use crate::catalog_queries::CatalogRecordSelection;

    watchdog::start();
    let archive = Archive::open(real_archive_path().map_err(|_| "configured Archive")?)?;
    let watch = ArchiveWatch::new(&archive);
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let scratch = tempfile::tempdir()?;
    let table = serde_json::to_value(collect(&parsed, scratch.path(), None)?)?;
    let mut rows = table
        .get("rows")
        .and_then(Value::as_array)
        .ok_or("action rows")?
        .iter();
    let mut counts = RangeCounts::default();
    let summary = parsed.visit_weapon_sources(
        CatalogRecordSelection::All,
        None,
        |index, snapshot| -> Result<(), super::ReducedError> {
            for owner in snapshot.rows() {
                for source in &owner.weapon_actions {
                    let row = rows.next().ok_or_else(super::incomplete)?;
                    assert_eq!(
                        row.pointer("/ownerRecordIndex/value"),
                        Some(&Value::from(index))
                    );
                    counts.compare(source, row)?;
                }
            }
            Ok(())
        },
    )?;
    super::completeness::inventory(super::PATH, summary.availability(), summary.coverage())?;
    assert!(rows.next().is_none());
    assert!(counts.beams > 0);
    watch.check().map_err(|_| "Archive changed during read")?;
    writeln!(io::stdout().lock(), "{counts:?}")?;
    Ok(())
}

#[derive(Default, Debug)]
struct RangeCounts {
    beams: usize,
    both_present: usize,
    absent_cells: usize,
}

impl RangeCounts {
    fn compare(
        &mut self,
        source: &super::WeaponActions<'_>,
        row: &Value,
    ) -> Result<(), super::ReducedError> {
        use serde_json::json;

        use super::{Number, WeaponActionKind, incomplete};

        assert_eq!(
            row.pointer("/componentOrdinal/value"),
            Some(&json!(source.owner().component_ordinal().value()))
        );
        let reduced = row
            .get("actionNodes")
            .and_then(Value::as_array)
            .ok_or_else(incomplete)?;
        assert_eq!(reduced.len(), source.action_nodes().len());
        for (original, node) in source.action_nodes().iter().zip(reduced) {
            let beam = node.pointer("/kind/type").and_then(Value::as_str) == Some("beam");
            let WeaponActionKind::Beam(fields) = original.kind() else {
                assert!(!beam);
                continue;
            };
            assert!(beam);
            assert_eq!(
                node.pointer("/sourceValueOrdinal/value"),
                Some(&json!(original.source_ordinal().value()))
            );
            self.beams += 1;
            let data = node.pointer("/kind/value").ok_or_else(incomplete)?;
            let full = fields.full_damage_range();
            let zero = fields.zero_damage_range();
            self.both_present += usize::from(full.value().is_some() && zero.value().is_some());
            for (name, cell) in [("fullDamageRange", full), ("zeroDamageRange", zero)] {
                assert_eq!(
                    data.get(format!("{name}Unit")).and_then(Value::as_str),
                    Some("metres")
                );
                assert_eq!(
                    data.get(name),
                    Some(&json!({
                        "state":cell.state(),
                        "value":cell.value().map(Number::from),
                        "containsEncryptedSource":cell.origin().contains_encrypted_source(),
                    }))
                );
                self.absent_cells +=
                    usize::from(cell.state() == p4kx_extraction::SourceValueState::Absent);
            }
        }
        Ok(())
    }
}
