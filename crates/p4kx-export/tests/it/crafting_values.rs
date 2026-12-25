// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Standalone crafting values and checked DataForge read parity.

use std::error::Error;

use p4kx_export::{CancelToken, CatalogError, CraftingValues, CraftingWarning, Filter};
use p4kx_extraction::{DataForge, EvidenceStatus};

use crate::crafting_detail_fixture as fixture;

type TestResult = Result<(), Box<dyn Error>>;

#[test]
fn unassessed_crafting_keeps_ordered_rewards_context_and_warnings() -> TestResult {
    for database in [
        fixture::unknown_ranges_database(),
        fixture::ambiguous_database(),
    ] {
        let bytes = database.build();
        let forge = DataForge::open(&bytes)?;
        let checked = p4kx_export::read_crafting(&forge, None, None)?;
        let values: CraftingValues<'_> =
            p4kx_export::read_crafting_values_only(&forge, None, None)?;
        assert!(
            matches!(values.evidence, EvidenceStatus::Unassessed),
            "explicit opt-out"
        );
        assert!(
            matches!(
                checked.warnings.as_slice(),
                [CraftingWarning::UnknownModifierRanges { .. }
                    | CraftingWarning::AmbiguousDismantle(_)]
            ),
            "fixture contains a real crafting warning"
        );
        assert_eq!(
            checked.reward_sources.len(),
            5,
            "reward source order is observable"
        );
        assert_eq!(
            values.data, checked,
            "same ordered selections, rewards and warnings"
        );
        assert_eq!(
            values.data.reward_chances(),
            checked.reward_chances(),
            "weighted rewards"
        );

        let filter = Filter::new("*/bp_craft_pick");
        let filtered = p4kx_export::read_crafting_values_only(&forge, Some(&filter), None)?;
        assert_eq!(
            filtered.data,
            p4kx_export::read_crafting(&forge, Some(&filter), None)?,
            "filtered recipes retain shared crafting context"
        );
        assert_eq!(filtered.data.blueprints.len(), 1, "one recipe matches");
        assert!(
            filtered.data.reward_sources.is_empty(),
            "all pools were filtered out"
        );
    }
    Ok(())
}

#[test]
fn cancellation_does_not_return_partial_crafting_values() -> TestResult {
    let bytes = fixture::database().build();
    let forge = DataForge::open(&bytes)?;
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(
        matches!(
            p4kx_export::read_crafting_values_only(&forge, None, Some(&cancel)),
            Err(CatalogError::Cancelled)
        ),
        "cancelled requests fail before producing values"
    );
    Ok(())
}
