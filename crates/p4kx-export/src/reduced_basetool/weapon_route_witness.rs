// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::io::{self, Write};

use p4kx_extraction::{Archive, ArchiveWatch};
use p4kx_testkit::{real_archive_path, watchdog};
use serde_json::Value;

use super::{Selected, TestResult, rows, selections};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};
use crate::catalog_rows::staged::StagedCatalogRows;
use crate::reduced_basetool::{
    ReducedError, attachable_modifiers, completeness, weapon_actions, weapon_combat_bases,
};

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_action_owners_have_complete_reduced_routes() -> TestResult {
    watchdog::start();
    let path = real_archive_path().map_err(|_| "configured Archive")?;
    let archive = Archive::open(path).map_err(|_| "open installed Archive")?;
    let watch = ArchiveWatch::new(&archive);
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let scratch = tempfile::tempdir()?;
    let attachments = attachable_modifiers::collect(&parsed, scratch.path(), None)?;
    let selected = Selected::read(&parsed, None, None)?;
    let mut actions = StagedCatalogRows::new(scratch.path(), None);
    let mut routes = StagedCatalogRows::new(scratch.path(), None);
    let mut modes = StagedCatalogRows::new(scratch.path(), None);
    let availability = project(&parsed, &selected, &mut actions, &mut routes, &mut modes)?;
    let actions = serde_json::to_value(actions.finish(availability)?)?;
    let owners = rows(&actions)?.len();
    report_actions(rows(&actions)?)?;
    report_modifiers(rows(&serde_json::to_value(&attachments)?)?)?;
    let mode_rows = modes.finish(availability)?.len();
    let output = serde_json::to_value(routes.finish(availability)?)?;
    let mut outcomes = BTreeMap::<&str, usize>::new();
    let mut competing = 0;
    let mut conflicting = 0;
    for row in rows(&output)? {
        let tag = row
            .pointer("/selection/value/type")
            .and_then(Value::as_str)
            .ok_or("route type")?;
        *outcomes.entry(tag).or_default() += 1;
        if let (Some(direct), Some(linked)) = (
            row.pointer("/selection/value/directAmmoRecordIndex/value"),
            row.pointer("/selection/value/linkedAmmoRecordIndex/value"),
        ) {
            let common = row.pointer("/selection/value/ammoRecordIndex/value");
            assert_eq!(common, (direct == linked).then_some(direct));
            competing += 1;
            conflicting += usize::from(direct != linked);
        }
    }
    assert!(owners > 0 && rows(&output)?.len() >= owners);
    watch.check().map_err(|_| "Archive changed during read")?;
    writeln!(
        io::stdout().lock(),
        "attachments={} owners={owners} modes={mode_rows} competing={competing} conflicting={conflicting} outcomes={outcomes:?}",
        attachments.len()
    )?;
    Ok(())
}

fn report_actions(actions: &[Value]) -> TestResult {
    let mut counts = BTreeMap::<&str, usize>::new();
    for action in actions {
        let nodes = action
            .get("actionNodes")
            .and_then(Value::as_array)
            .ok_or("action nodes")?;
        for node in nodes {
            let tag = node
                .pointer("/kind/type")
                .and_then(Value::as_str)
                .ok_or("action kind")?;
            *counts.entry(tag).or_default() += 1;
        }
    }
    writeln!(io::stdout().lock(), "actionKinds={counts:?}")?;
    Ok(())
}

fn report_modifiers(attachments: &[Value]) -> TestResult {
    let mut nested_salvage = 0;
    for attachment in attachments {
        let slots = attachment
            .pointer("/modifiers/value")
            .and_then(Value::as_array);
        let mut found = false;
        for slot in slots.into_iter().flatten() {
            match slot.pointer("/value/type").and_then(Value::as_str) {
                Some("itemPortTraversal") => {
                    let children = slot
                        .pointer("/value/value/modifiers/value")
                        .and_then(Value::as_array);
                    found |= children.into_iter().flatten().any(|entry| {
                        entry.pointer("/value/value/weaponModifier/value/weaponStats/value/salvageModifier/value")
                            .is_some_and(Value::is_object)
                    });
                }
                Some("authored") => assert!(
                    slot.pointer("/value/value/sourceType").is_some(),
                    "the fallback retains the source type"
                ),
                _ => {}
            }
        }
        nested_salvage += usize::from(found);
    }
    writeln!(io::stdout().lock(), "nestedSalvageOwners={nested_salvage}")?;
    Ok(())
}

fn project(
    parsed: &crate::catalog_queries::ParsedCatalogQueries<'_>,
    selected: &Selected,
    actions: &mut StagedCatalogRows<'_>,
    routes: &mut StagedCatalogRows<'_>,
    modes: &mut StagedCatalogRows<'_>,
) -> TestResult<crate::catalog_queries::DatasetAvailability> {
    let summary = parsed.visit_combined_weapons(
        CatalogRecordSelection::All,
        None,
        |index, snapshot| -> Result<(), ReducedError> {
            for owner in snapshot.rows() {
                let source = &owner.combat.projectile_ammo;
                completeness::inventory(
                    selections::PATH,
                    snapshot.availability(),
                    &source.dependency_coverage,
                )?;
                for action in &owner.actions {
                    weapon_actions::append(actions, index, action, None)?;
                    let ordinal = action.owner().component_ordinal().value();
                    let has_selection = source
                        .selections
                        .iter()
                        .any(|row| row.owner().component_ordinal().value() == ordinal);
                    let declared = owner
                        .declarations
                        .iter()
                        .any(|row| row.owner.component_ordinal().value() == ordinal);
                    assert_ne!(
                        has_selection, declared,
                        "one outcome group per physical component"
                    );
                }
                selections::append(routes, &source.selections, &selected.borrow())?;
                selections::append_declarations(routes, &owner.declarations, &selected.borrow())?;
                weapon_combat_bases::append(
                    modes,
                    index,
                    &owner.combat.combat_bases,
                    &selected.items,
                    &selected.ammo,
                    None,
                )?;
            }
            Ok(())
        },
    )?;
    let availability = summary.availability();
    completeness::inventory(weapon_actions::PATH, availability, summary.coverage())?;
    Ok(availability)
}
