// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{EvidenceMode, SourceUses};

use super::walk_fixture;
use crate::build::original_input::test_support::{self, TestResult};
use crate::source_value_catalog;

#[test]
fn indexing_values_keeps_the_observed_arena_and_diagnostic_paths() -> TestResult {
    let uses = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
    test_support::with_field_sources(&walk_fixture::database(), uses, |input| {
        let record = input.forge().record(0).ok_or("nested owner")?;
        let tree = record.tree()?;
        let scope = input.record_scope(&record, &tree)?;
        let indexed = source_value_catalog::read_indexed_values(&scope, None)?;
        let observed = source_value_catalog::read_indexed_arena(&scope, None, |_| {})?;
        assert_eq!(
            serde_json::to_value(indexed.source)?,
            serde_json::to_value(observed.source)?,
            "all values and container links including malformed and null elements"
        );
        let indexed = indexed.facts;
        let observed = observed.facts;
        assert_eq!(
            indexed.facts().len(),
            observed.facts().len(),
            "same number of facts"
        );
        let facts = indexed.facts().iter().zip(observed.facts());
        for (fact, expected) in facts {
            assert_eq!(
                indexed.logical_path(fact)?,
                observed.logical_path(expected)?,
                "on-demand path"
            );
            assert_eq!(
                indexed.span(fact)?,
                observed.span(expected)?,
                "container extent"
            );
        }
        Ok(())
    })
}
