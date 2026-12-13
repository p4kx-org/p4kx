// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{SourceLocation, SourceUseRole};

use super::CatalogRecordSelection;
use super::plan::{Lookup, Plan};
use super::read::{self, Retention};
use crate::build::original_input::test_support::{self, TestResult};
use crate::mission_intros::test_fixture as fixture;

#[test]
fn failed_reverse_owner_retains_its_original_header_selectors() -> TestResult {
    const SELECTED: u32 = 1;
    const OUTSIDE: u64 = 2;
    let bytes = fixture::unreadable_outside_body_database();
    test_support::with_projection(&bytes, |forge, projection| {
        let input = projection.original();
        let selection = Lookup::Owners(CatalogRecordSelection::RecordIndex(SELECTED));
        let plan = Plan::read(forge, input, selection, None)?;
        let result = read::read(forge, projection, plan, Retention::Details, None)?;
        let parent = result
            .rows
            .iter()
            .find(|row| row.base.sub_contract_guid.value().is_none())
            .ok_or("the selected parent contract")?;
        let [required] = parent
            .required_intros
            .value()
            .ok_or("the original requirement")?
            .as_slice()
        else {
            return Err("one required completion tag".into());
        };
        let origin = required.intro_contracts.origin();
        assert!(
            !origin.source_set_complete(),
            "the failed original body leaves the grant survey incomplete"
        );
        let inventory = input.origins().uses.freeze()?;
        let uses = inventory.select_uses(origin.source_uses_refs())?;
        for field_name in ["fileName", "sourceType"] {
            assert!(uses.iter_uses().any(|used| used.role() == SourceUseRole::Selector && matches!(
                used.location(), SourceLocation::Subresource { namespace, indices, field }
                if namespace == "dataforgeRecordHeader" && indices.as_slice() == [OUTSIDE] && field == field_name
            )), "the incomplete join cites the actual readable outside {field_name} selector");
        }
        Ok(())
    })
}
