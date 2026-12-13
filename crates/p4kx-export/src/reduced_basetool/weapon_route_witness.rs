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
    let mode_rows = {
        let output = serde_json::to_value(modes.finish(availability)?)?;
        let projected = rows(&output)?;
        report_modes(rows(&actions)?, projected)?;
        projected.len()
    };
    let output = serde_json::to_value(routes.finish(availability)?)?;
    let projected = rows(&output)?;
    let RouteCounts {
        outcomes,
        reasons,
        attachments_found,
        complete_defaults,
    } = check_routes(projected)?;
    assert!(owners > 0 && projected.len() >= owners);
    if session
        .build()
        .is_some_and(|build| build.change_number() == "13220821")
    {
        super::tools::check_live_default_reference(&parsed, projected)?;
    }
    watch.check().map_err(|_| "Archive changed during read")?;
    writeln!(
        io::stdout().lock(),
        "attachments={} owners={owners} modes={mode_rows} reasons={reasons:?} defaultAttachments={attachments_found} completeDefaults={complete_defaults} outcomes={outcomes:?}",
        attachments.len()
    )?;
    Ok(())
}

#[derive(Default)]
struct RouteCounts<'rows> {
    outcomes: BTreeMap<&'rows str, usize>,
    reasons: BTreeMap<&'rows str, usize>,
    attachments_found: usize,
    complete_defaults: usize,
}

fn check_routes(routes: &[Value]) -> TestResult<RouteCounts<'_>> {
    let mut counts = RouteCounts::default();
    for row in routes {
        let selection = row.pointer("/selection/value").ok_or("selection")?;
        let tag = selection
            .get("type")
            .and_then(Value::as_str)
            .ok_or("route type")?;
        *counts.outcomes.entry(tag).or_default() += 1;
        if tag != "otherMagazineRoute" {
            continue;
        }
        let reason = selection
            .get("reason")
            .and_then(Value::as_str)
            .ok_or("route reason")?;
        *counts.reasons.entry(reason).or_default() += 1;
        if row
            .pointer("/actionSourceValueOrdinal/state")
            .and_then(Value::as_str)
            == Some("absent")
        {
            let (total, complete) = super::tools::check_default_attachments(row, selection)?;
            counts.attachments_found += total;
            counts.complete_defaults += usize::from(complete);
        } else {
            let direct = selection
                .pointer("/directAmmoRecordIndex/value")
                .ok_or("direct candidate")?;
            let linked = selection
                .pointer("/linkedAmmoRecordIndex/value")
                .ok_or("linked candidate")?;
            let common = selection.pointer("/ammoRecordIndex/value");
            assert_eq!(common, (direct == linked).then_some(direct));
            assert_eq!(
                reason,
                if direct == linked {
                    "agreeingAlternatives"
                } else {
                    "conflictingAlternatives"
                }
            );
        }
    }
    Ok(counts)
}

fn report_modes(actions: &[Value], projected: &[Value]) -> TestResult {
    let mut by_component = BTreeMap::new();
    for row in actions {
        let nodes = row
            .get("actionNodes")
            .and_then(Value::as_array)
            .ok_or("nodes")?;
        assert!(
            by_component.insert(component(row)?, nodes).is_none(),
            "unique physical component"
        );
    }
    let mut counts = BTreeMap::new();
    let mut nominal_bursts = 0;
    let mut linked_branches = 0;
    let mut charge_multipliers = 0;
    for row in projected {
        let model = row.pointer("/model/value").ok_or("classified mode")?;
        let kind = model
            .get("type")
            .and_then(Value::as_str)
            .ok_or("model kind")?;
        *counts.entry(kind).or_insert(0_usize) += 1;
        if !matches!(kind, "burst" | "charge" | "conditional") {
            continue;
        }
        let nodes = by_component.get(&component(row)?).ok_or("mode component")?;
        let ordinal = row
            .get("actionSourceValueOrdinal")
            .ok_or("mode occurrence")?;
        let action = nodes
            .iter()
            .find(|node| node.get("sourceValueOrdinal") == Some(ordinal))
            .ok_or("mode action")?;
        let inputs = model.get("values").ok_or("mode inputs")?;
        match kind {
            "burst" => nominal_bursts += usize::from(check_burst(row, action, inputs)),
            "charge" => charge_multipliers += usize::from(check_charge(nodes, action, inputs)?),
            _ => linked_branches += check_conditional(nodes, action, inputs)?,
        }
    }
    writeln!(
        io::stdout().lock(),
        "models={counts:?} nominalBursts={nominal_bursts} chargeMultipliers={charge_multipliers} linkedBranches={linked_branches}"
    )?;
    Ok(())
}

fn check_burst(row: &Value, action: &Value, inputs: &Value) -> bool {
    assert_eq!(
        action.pointer("/kind/value/fireRate"),
        inputs.get("fireRateRpm")
    );
    assert!(inputs.get("shotCount").is_some() && inputs.get("cooldownTime").is_some());
    let nominal = inputs.get("damage").is_some();
    if nominal {
        assert!(
            row.pointer("/ammunitionRecordIndex/value")
                .is_some_and(Value::is_u64)
        );
    } else {
        assert!(
            inputs
                .pointer("/projectileOutcome/type")
                .is_some_and(Value::is_string)
        );
    }
    nominal
}

fn check_charge(nodes: &[Value], action: &Value, inputs: &Value) -> TestResult<bool> {
    assert_eq!(
        action.pointer("/kind/value/weaponAction"),
        inputs.get("weaponAction")
    );
    assert!(inputs.get("chargeTime").is_some());
    let has_multiplier = inputs
        .pointer("/maxChargeModifier/value/damageMultiplier/value/finite")
        .is_some_and(Value::is_number);
    check_child(nodes, inputs, "weaponAction", "actionSourceValueOrdinal")?;
    Ok(has_multiplier)
}

fn check_conditional(nodes: &[Value], action: &Value, inputs: &Value) -> TestResult<usize> {
    let mut linked_branches = 0;
    assert_eq!(
        action.pointer("/kind/value"),
        Some(inputs),
        "ordered conditional slots"
    );
    let branches = inputs
        .pointer("/conditionalWeaponActions/value")
        .and_then(Value::as_array);
    for slot in branches.into_iter().flatten() {
        if let Some(branch) = slot.get("value").filter(|value| !value.is_null()) {
            linked_branches += usize::from(check_child(
                nodes,
                branch,
                "weaponAction",
                "actionSourceValueOrdinal",
            )?);
        }
    }
    check_child(
        nodes,
        inputs,
        "defaultWeaponAction",
        "defaultActionSourceValueOrdinal",
    )?;
    Ok(linked_branches)
}

fn component(row: &Value) -> TestResult<(u64, u64)> {
    let owner = row
        .pointer("/ownerRecordIndex/value")
        .and_then(Value::as_u64)
        .ok_or("owner")?;
    let ordinal = row
        .pointer("/componentOrdinal/value")
        .and_then(Value::as_u64)
        .ok_or("component")?;
    Ok((owner, ordinal))
}

fn check_child(nodes: &[Value], slot: &Value, index: &str, ordinal: &str) -> TestResult<bool> {
    let target = slot
        .get(index)
        .and_then(|cell| cell.get("value"))
        .ok_or("slot state")?;
    let child = slot.get(ordinal).ok_or("child occurrence")?;
    if target.is_null() {
        assert!(child.is_null(), "unavailable slot has no child");
        return Ok(false);
    }
    let position = usize::try_from(target.as_u64().ok_or("child index")?)?;
    assert_eq!(
        nodes
            .get(position)
            .and_then(|node| node.get("sourceValueOrdinal")),
        Some(child)
    );
    Ok(true)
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
                selections::append_declarations(routes, owner, &selected.borrow(), parsed, None)?;
                weapon_combat_bases::append(
                    modes,
                    index,
                    owner,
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
