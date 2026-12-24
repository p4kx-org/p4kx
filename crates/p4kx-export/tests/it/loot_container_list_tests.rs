// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession, loot};
use p4kx_export::{CatalogError, StarmapTraversalBudget};
use p4kx_extraction::CancelToken;
use p4kx_testkit::{DataForgeBuilder, TestEntry, TestRecord, TestStruct};

use super::super::field_origin::{LITERAL, main_system, target};
use super::{MARKER, PLANET, REACHED, UNUSED, branch, only_row, with_parent, with_parent_entries};
use crate::health_origin_assertions as proof;
use crate::health_origin_fixture::{Fixture, Input, TestResult};
use crate::marker_projection::project_full_value;
use crate::sdk_fixture_catalogs::assert_marker_inventory;

#[test]
fn complete_loot_list_matches_parent_and_unresolved_keys() -> TestResult {
    let single = branch(PLANET, MARKER, "1", true);
    let ambiguous = format!("{single}{}", branch(UNUSED, MARKER, "100", false));
    for children in [single, ambiguous] {
        let fixture = with_parent(&children)?;
        let (_, catalog) = fixture.diagnostic()?;
        let snapshot =
            loot::read_loot_containers(&fixture.archive, StarmapTraversalBudget::new(), None)?;
        assert_marker_inventory(&snapshot.source_inventory);
        assert!(
            snapshot.coverage.is_complete(),
            "fully examined competing placements still establish the canonical null parent"
        );
        let mut expected = proof::at(&catalog, "/lootContainers")?.clone();
        project_full_value(&mut expected)?;
        assert_eq!(
            serde_json::to_value(snapshot.rows)?,
            expected,
            "every parent state, count and marker matches the producer"
        );
    }
    Ok(())
}

#[test]
fn unreadable_sibling_keeps_the_verified_loot_row_without_certifying_absence() -> TestResult {
    const BROKEN: &str = "Data/ObjectContainers/PU/Synthetic/Broken.socpak";
    let children = format!(
        r#"<Child name="{BROKEN}" external="1" pos="0,0,0"/>
           <Child name="{REACHED}" external="1" pos="1,0,0"/>"#
    );
    let fixture = with_parent_entries(
        &children,
        [TestEntry::stored(BROKEN, b"not a nested Archive").encrypted()],
    )?;
    let snapshot =
        loot::read_loot_containers(&fixture.archive, StarmapTraversalBudget::new(), None)?;
    assert_marker_inventory(&snapshot.source_inventory);
    assert!(
        !snapshot.coverage.placements_complete && !snapshot.coverage.is_complete(),
        "the broken sibling could conceal more placements"
    );
    let [row] = snapshot.rows.as_slice() else {
        return Err("the readable sibling must supply exactly one row".into());
    };
    let (_, catalog) = fixture.diagnostic()?;
    let mut expected = only_row(&catalog)?.clone();
    project_full_value(&mut expected)?;
    assert_eq!(
        serde_json::to_value(row)?,
        expected,
        "the surviving row retains every canonical value and marker"
    );
    Ok(())
}

#[test]
fn loot_list_preserves_traversal_limits_and_cancellation() -> TestResult {
    let fixture = with_parent(&branch(PLANET, MARKER, "1", true))?;
    let session = CatalogQuerySession::open(
        &fixture.archive,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let budget = StarmapTraversalBudget::new().with_placed_children_per_system(0);
    let limited = session.read_loot_containers(budget, None)?;
    assert!(
        !limited.coverage.is_complete(),
        "a truncated placement graph cannot establish absence"
    );
    let parsed = session.parsed(None)?;
    let values = parsed.values_only().read_loot_containers(budget, None)?;
    crate::sdk_marker_values::check(&limited.rows, &values.rows)?;
    assert!(
        values.issues.interrupted_placements,
        "limited traversal remains observable"
    );
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(
        matches!(
            parsed
                .values_only()
                .read_loot_containers(StarmapTraversalBudget::new(), Some(&cancel)),
            Err(CatalogError::Cancelled)
        ),
        "a cancelled values read returns no rows"
    );
    assert!(
        matches!(
            parsed.read_loot_containers(StarmapTraversalBudget::new(), Some(&cancel)),
            Err(CatalogError::Cancelled)
        ),
        "a cancelled read returns no successful snapshot"
    );
    Ok(())
}

#[test]
fn archive_without_admission_has_a_complete_empty_loot_list() -> TestResult {
    let database = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("Other"))
        .record(TestRecord::new(
            1,
            "Other",
            "Other.Unrelated",
            "libs/foundry/records/other/unrelated.xml",
        ))
        .build();
    let fixture = Fixture::open(
        &database,
        Input::Encrypted,
        vec![main_system(LITERAL), target()],
    )?;
    let snapshot =
        loot::read_loot_containers(&fixture.archive, StarmapTraversalBudget::new(), None)?;
    assert_marker_inventory(&snapshot.source_inventory);
    assert_eq!(
        snapshot.coverage.admission,
        loot::LootDocumentAdmission::Absent,
        "an unrelated Record does not activate the Loot walk"
    );
    assert!(
        snapshot.coverage.is_complete() && snapshot.rows.is_empty(),
        "verified absent admission proves an empty canonical list"
    );
    Ok(())
}
