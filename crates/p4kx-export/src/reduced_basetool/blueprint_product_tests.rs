// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde_json::{Value, json};

use super::{TestResult, fixture, rows};
use crate::catalog_queries::CatalogRecordSelection;
use crate::reduced_basetool::blueprints::PRESENTATIONS;
use crate::reduced_basetool::{ReducedError, blueprint_catalog, selected_texts::SelectedTexts};

#[test]
fn keeps_dangling_product_at_its_physical_blueprint_with_diagnostic() -> TestResult {
    let database = fixture::database_with_primary_product(fixture::PrimaryProduct::MISSING);
    fixture::with_queries(&database, |parsed, scratch| {
        let canonical =
            parsed.with_blueprints(CatalogRecordSelection::All, None, |snapshot| {
                serde_json::to_value(snapshot.presentations())
            })??;
        let catalog =
            blueprint_catalog::collect(parsed, scratch, None, &mut SelectedTexts::default())?;
        let definitions = serde_json::to_value(catalog.definitions)?;
        let presentations = serde_json::to_value(catalog.presentations)?;
        let tiers = serde_json::to_value(catalog.tiers)?;
        assert_eq!(rows(&definitions)?.len(), 2);
        assert_eq!(rows(&tiers)?.len(), 4);
        let [primary, alias] = rows(&presentations)? else {
            return Err("both physical Blueprint aliases are exported".into());
        };
        assert_eq!(primary.pointer("/blueprint/recordIndex"), Some(&json!(0)));
        assert_eq!(alias.pointer("/blueprint/recordIndex"), Some(&json!(1)));
        assert_eq!(
            primary.get("diagnostic"),
            Some(&json!({
                "kind": "verifiedMissingProducedItemTarget",
                "targetGuid": {
                    "state": "present",
                    "value": "00000000-0000-0000-0000-000011777338",
                    "containsEncryptedSource": true
                }
            }))
        );
        assert_eq!(
            primary.get("producedItem"),
            Some(&json!({"state": "unreadable", "value": null, "containsEncryptedSource": null}))
        );
        assert_eq!(
            primary.get("dismantle"),
            Some(&json!({"state": "absent", "value": null, "containsEncryptedSource": null}))
        );
        verify_canonical_presentation(&canonical, primary)?;
        assert!(
            alias.get("diagnostic").is_none(),
            "the physical alias still has a resolved product"
        );
        assert_eq!(
            alias.pointer("/producedItem/state"),
            Some(&json!("present"))
        );
        assert_eq!(alias.pointer("/dismantle/state"), Some(&json!("present")));
        Ok(())
    })
}

fn verify_canonical_presentation(canonical: &Value, primary: &Value) -> TestResult {
    let canonical = canonical
        .as_array()
        .and_then(|rows| rows.first())
        .ok_or("original physical Blueprint presentation")?;
    assert!(
        canonical.get("diagnostic").is_none()
            && canonical.get("missingProducedItemTarget").is_none(),
        "canonical wire shape stays unchanged"
    );
    for field in ["producedItem", "dismantle"] {
        let reduced = primary.get(field).ok_or("selected reduced cell")?;
        let original = canonical.get(field).ok_or("selected canonical cell")?;
        for member in ["state", "value", "containsEncryptedSource"] {
            assert_eq!(
                reduced.get(member),
                original.get(member),
                "{field}/{member}"
            );
        }
    }
    Ok(())
}

#[test]
fn unreadable_product_ancestor_still_blocks_the_reduced_catalog() -> TestResult {
    let database =
        fixture::database_with_primary_product(fixture::PrimaryProduct::UnreadableProcess);
    fixture::with_queries(&database, |parsed, scratch| {
        let result =
            blueprint_catalog::collect(parsed, scratch, None, &mut SelectedTexts::default());
        assert!(
            matches!(result, Err(ReducedError::IncompleteScope(PRESENTATIONS))),
            "an unreadable process is not a proved missing product target"
        );
        Ok(())
    })
}
