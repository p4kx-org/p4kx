// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use jsonschema::Validator;
use serde_json::{Value, json};

use super::{TestResult, minimal_catalog};

pub(super) fn assert_unknown_nested_fields(validator: &Validator, catalog: Value) -> TestResult {
    let mut unknown_kind = catalog.clone();
    for (path, key, value) in [
        ("", "starmap", json!([{"guid": "x"}])),
        ("/completeness", "starmap", json!({"status": "complete"})),
        ("/source", "extra", json!(true)),
        ("/completeness/items", "extra", json!(true)),
        ("/items/0/recordIndex", "extra", json!(true)),
    ] {
        let object = unknown_kind
            .pointer_mut(path)
            .and_then(Value::as_object_mut)
            .ok_or(path)?;
        assert!(
            object.insert(key.to_owned(), value).is_none(),
            "{path}/{key} is a new field"
        );
    }
    assert!(
        validator.is_valid(&unknown_kind),
        "unknown kinds and fields everywhere"
    );

    let mut unknown_ingredient = catalog;
    let ingredient = unknown_ingredient
        .pointer_mut("/projections/blueprintPresentation/rows/0/ingredients/0")
        .and_then(Value::as_object_mut)
        .ok_or("the blueprint ingredient")?;
    assert!(
        ingredient.insert("extra".to_owned(), json!(true)).is_none(),
        "extra is a new ingredient field"
    );
    assert!(
        validator.is_valid(&unknown_ingredient),
        "unknown fields in an ingredient"
    );
    Ok(())
}

pub(super) fn assert_unknown_canonical_fields(
    validator: &Validator,
    catalog: &Value,
) -> TestResult {
    for pointer in [
        "/definitions/blueprintCategories/rows/0",
        "/definitions/gameplayProperties/rows/0",
        "/definitions/commodities/rows/0",
        "/projections/commodityPresentation/rows/0",
    ] {
        let mut unknown = catalog.clone();
        unknown
            .pointer_mut(pointer)
            .and_then(Value::as_object_mut)
            .ok_or("the canonical row")?
            .insert("extra".to_owned(), json!(true));
        assert!(validator.is_valid(&unknown), "unknown fields in {pointer}");
    }

    Ok(())
}

#[test]
fn crafting_fields_allow_additions_but_cost_meanings_are_closed() -> TestResult {
    let validator = jsonschema::validator_for(&p4kx_export::catalog_schema())?;
    let catalog = minimal_catalog();
    let mut unknown_field = catalog.clone();
    unknown_field["configurations"]["blueprintTiers"]["rows"][0]["costs"][0]["extra"] = json!(true);
    unknown_field["projections"]["blueprintPresentation"]["rows"][0]["dismantle"]["value"]["extra"] =
        json!(true);
    unknown_field["configurations"]["craftingGlobal"]["rows"][0]["extra"] = json!(true);
    assert!(
        validator.is_valid(&unknown_field),
        "unknown fields are additive"
    );

    let mut unknown_cost = catalog;
    unknown_cost["configurations"]["blueprintTiers"]["rows"][0]["costs"][0]["meaning"]["type"] =
        json!("bundle");
    assert!(
        !validator.is_valid(&unknown_cost),
        "cost meanings have a closed shape"
    );

    Ok(())
}
