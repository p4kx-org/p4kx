// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use serde_json::{Value, json};

use super::{
    ReducedError, Selected, TestResult, ammo_definitions, fixture, item_definitions, selections,
};
use crate::catalog_queries::{CatalogRecordSelection, DatasetAvailability, ParsedCatalogQueries};
use crate::catalog_rows::staged::StagedCatalogRows;

#[test]
fn ignored_primary_keeps_the_physical_default_as_separate_evidence() -> TestResult {
    super::with_queries(|parsed, forge, scratch| {
        let targets = Selected::read(parsed, None, None)?;
        let owner = super::record_index(forge, fixture::TOOL)?;
        let row = project(parsed, scratch, owner, &targets)?;
        let route = declaration(&row, "attachmentMagazine")?;
        assert_eq!(
            route.get("shouldIgnorePrimaryAmmoContainer"),
            Some(&cell(true))
        );
        let ignored = super::record_index(forge, fixture::MAGAZINE)?;
        let primary = super::record_index(forge, fixture::PRIMARY)?;
        assert_eq!(route.get("magazineRecordIndex"), Some(&cell(ignored)));
        assert_eq!(route.get("linkedAmmoRecordIndex"), Some(&cell(primary)));
        assert_eq!(route.get("defaultAttachmentsComplete"), Some(&json!(true)));
        let mounted = super::record_index(forge, fixture::ALTERNATE)?;
        let guid = forge.record(mounted).ok_or("attached tool module")?.guid();
        let other = super::record_index(forge, fixture::SECONDARY)?;
        let attachments = route
            .get("defaultAttachments")
            .and_then(Value::as_array)
            .ok_or("attachments")?;
        let [attachment] = attachments.as_slice() else {
            return Err("only one of the two ports has a default".into());
        };
        assert_eq!(
            attachment.get("port"),
            Some(&json!({"ownerRecordIndex": owner, "componentOrdinal": 2, "portOrdinal": 1}))
        );
        assert_eq!(attachment.get("portName"), Some(&cell("module")));
        assert_eq!(
            attachment.get("attachmentGuid"),
            Some(&cell(guid.to_string()))
        );
        assert_eq!(attachment.get("magazineRecordIndex"), Some(&cell(mounted)));
        assert_eq!(attachment.get("ammoRecordIndex"), Some(&cell(other)));
        assert_eq!(
            attachment.get("declaredContainer"),
            Some(&json!({"type": "none"}))
        );
        Ok(())
    })
}

#[test]
fn ignored_primary_still_matches_the_mounted_record() -> TestResult {
    super::with_queries(|parsed, forge, scratch| {
        let targets = Selected::read(parsed, None, None)?;
        let owner = super::record_index(forge, fixture::PRIMARY_TOOL)?;
        let row = project(parsed, scratch, owner, &targets)?;
        let route = declaration(&row, "attachmentMagazine")?;
        assert_eq!(
            route.pointer("/defaultAttachments/0/declaredContainer"),
            Some(&json!({"type": "primary"}))
        );
        Ok(())
    })
}

#[test]
fn conditional_slots_retain_order_repeats_and_unevaluated_conditions() -> TestResult {
    super::with_queries(|parsed, forge, scratch| {
        let targets = Selected::read(parsed, None, None)?;
        let owner = super::record_index(forge, fixture::CONDITIONAL_TOOL)?;
        let row = project(parsed, scratch, owner, &targets)?;
        let route = declaration(&row, "conditionalMagazine")?;
        assert_eq!(
            route.get("shouldIgnorePrimaryAmmoContainer"),
            Some(&cell(false))
        );
        assert!(
            route.get("magazineRecordIndex").is_none(),
            "a conditional slot is not a primary declaration"
        );
        let index = super::record_index(forge, fixture::MAGAZINE)?;
        let alternate = super::record_index(forge, fixture::ALTERNATE)?;
        let slot = |target, state: &str| {
            cell(json!({
                "magazineRecordIndex": cell(target),
                "conditionState": state,
            }))
        };
        let expected = cell(json!([
            slot(alternate, "present"),
            slot(index, "null"),
            slot(alternate, "null"),
        ]));
        assert_eq!(route.get("secondaryMagazines"), Some(&expected));
        assert_eq!(
            route.pointer("/defaultAttachments/0/declaredContainer"),
            Some(&json!({"type": "secondary", "slotIndex": 1}))
        );
        Ok(())
    })
}

#[test]
fn ambiguous_and_missing_targets_do_not_create_a_default_binding() -> TestResult {
    super::with_queries(|parsed, forge, scratch| {
        let targets = Selected::read(parsed, None, None)?;
        for (id, target) in [
            (fixture::MISSING_TARGET, None),
            (
                fixture::AMBIGUOUS_TARGET,
                Some(fixture::MULTIPLE_CONTAINERS),
            ),
        ] {
            let owner = super::record_index(forge, id)?;
            let row = project(parsed, scratch, owner, &targets)?;
            let route = declaration(&row, "attachmentMagazine")?;
            let expected = target
                .map(|guid| super::record_index(forge, guid))
                .transpose()?
                .map(cell);
            assert_eq!(route.get("magazineRecordIndex"), expected.as_ref());
            assert!(
                route.get("linkedAmmoRecordIndex").is_none(),
                "a link needs exactly one resolved target"
            );
            assert_eq!(route.get("defaultAttachments"), Some(&json!([])));
            assert_eq!(route.get("defaultAttachmentsComplete"), Some(&json!(false)));
            let [entry] = route["unplacedAttachments"]
                .as_array()
                .ok_or("unplaced")?
                .as_slice()
            else {
                return Err("only the occupied port is unplaced".into());
            };
            assert_eq!(entry.get("portName"), Some(&cell("module")));
            assert!(entry["entityClassReference"]["value"].is_string());
            assert_eq!(entry.get("entityClassName"), Some(&Value::Null));
            let reason = if target.is_some() {
                "ambiguousContainer"
            } else {
                "unknownEntity"
            };
            assert_eq!(entry.get("reasons"), Some(&json!([reason])));
        }
        Ok(())
    })
}

#[test]
fn competing_declarations_and_action_candidates_keep_distinct_reasons() -> TestResult {
    super::with_queries(|parsed, forge, scratch| {
        let targets = Selected::read(parsed, None, None)?;
        let owner = super::record_index(forge, fixture::COMPETING_TOOL)?;
        let row = project(parsed, scratch, owner, &targets)?;
        let route = declaration(&row, "competingDeclarations")?;
        assert_eq!(route.get("defaultAttachmentsComplete"), Some(&json!(true)));
        assert_eq!(route.get("unplacedAttachments"), Some(&json!([])));
        let direct = super::record_index(forge, fixture::PRIMARY)?;
        let linked = super::record_index(forge, fixture::SECONDARY)?;
        assert_eq!(route.get("directAmmoRecordIndex"), Some(&cell(direct)));
        assert_eq!(route.get("linkedAmmoRecordIndex"), Some(&cell(linked)));
        for (id, reason) in [
            (fixture::SAME, "agreeingAlternatives"),
            (fixture::CONFLICT, "conflictingAlternatives"),
        ] {
            let action = project(parsed, scratch, super::record_index(forge, id)?, &targets)?;
            let value = action.pointer("/selection/value").ok_or("action route")?;
            assert_eq!(value.get("reason"), Some(&json!(reason)));
            assert!(
                value.get("boundAlternative").is_none(),
                "slot identity does not select between competing sources"
            );
        }
        Ok(())
    })
}

#[test]
fn omitted_default_targets_fail_even_if_the_primary_target_exists() -> TestResult {
    super::with_queries(|parsed, forge, scratch| {
        let owner = super::record_index(forge, fixture::TOOL)?;
        let mounted = super::record_index(forge, fixture::ALTERNATE)?;
        let other = super::record_index(forge, fixture::SECONDARY)?;
        for (excluded_ammo, excluded_item, table, omitted) in [
            (None, Some(mounted), item_definitions::PATH, mounted),
            (Some(other), None, ammo_definitions::PATH, other),
        ] {
            let targets = Selected::read(parsed, excluded_ammo, excluded_item)?;
            let result = project(parsed, scratch, owner, &targets);
            assert!(
                matches!(result, Err(ReducedError::UnresolvedRecordLink { path, index }) if path == table && index == omitted),
                "default attachment must join its own physical target in {table}"
            );
        }
        Ok(())
    })
}

fn cell(value: impl Into<Value>) -> Value {
    Value::Object(
        [
            ("state".to_owned(), Value::from("present")),
            ("value".to_owned(), value.into()),
            ("containsEncryptedSource".to_owned(), Value::Bool(true)),
        ]
        .into_iter()
        .collect(),
    )
}

fn declaration<'row>(row: &'row Value, reason: &str) -> TestResult<&'row Value> {
    assert_eq!(
        row.pointer("/actionSourceValueOrdinal/state"),
        Some(&json!("absent"))
    );
    assert_eq!(
        row.pointer("/selection/containsEncryptedSource"),
        Some(&json!(true))
    );
    let route = row.pointer("/selection/value").ok_or("declaration")?;
    assert_eq!(route.get("type"), Some(&json!("otherMagazineRoute")));
    assert_eq!(route.get("reason"), Some(&json!(reason)));
    for field in ["ammoRecordIndex", "boundAlternative"] {
        assert!(
            route.get(field).is_none(),
            "absence of an action cannot justify {field}"
        );
    }
    Ok(route)
}

fn project(
    parsed: &ParsedCatalogQueries<'_>,
    scratch: &Path,
    record: u32,
    selected: &Selected,
) -> Result<Value, ReducedError> {
    let targets = selected.borrow();
    let mut staged = StagedCatalogRows::new(scratch, None);
    let summary = parsed.visit_combined_weapons(
        CatalogRecordSelection::RecordIndex(record),
        None,
        |_, snapshot| -> Result<(), ReducedError> {
            for owner in snapshot.rows() {
                selections::append(
                    &mut staged,
                    &owner.combat.projectile_ammo.selections,
                    &targets,
                )?;
                selections::append_declarations(&mut staged, owner, &targets, parsed, None)?;
            }
            Ok(())
        },
    )?;
    assert!(
        matches!(summary.availability(), DatasetAvailability::Available),
        "the fixture must expose its equipment records"
    );
    let mut table = serde_json::to_value(staged.finish(summary.availability())?)?;
    let rows = table
        .get_mut("rows")
        .and_then(Value::as_array_mut)
        .ok_or(ReducedError::IncompleteScope(selections::PATH))?;
    let [row] = rows.as_mut_slice() else {
        return Err(ReducedError::IncompleteScope(selections::PATH));
    };
    Ok(row.take())
}
