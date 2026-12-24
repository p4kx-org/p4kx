// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    LocationEntityDeclaration, LocationEntityDeclarationSnapshot, LocationEntityKind,
    with_location_entity_declarations,
};
use p4kx_export::{CatalogPublicationMode, Filter};
use p4kx_extraction::{DataForgeEntry, Language, SourceValueState};

use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult, at, guid};
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

#[path = "location_entity_fixture.rs"]
mod fixture;
#[path = "catalog_location_entity_hauling.rs"]
mod hauling;
#[path = "location_query_values.rs"]
mod values;

use fixture::{DUPLICATE, MISSING, database};

const TABLE: &str = "/definitions/locationEntityDeclarations";

#[test]
fn location_entity_declarations_match_catalog_and_preserve_source_slots() -> TestResult {
    let (_folder, archive) = common::open(&database(), DcbOrigin::Plain)?;
    let mut options = common::options();
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    let entry = DataForgeEntry::read(&archive)?;
    let catalog = FixtureCatalogs::build(&archive, &entry, options)?;
    let expected = at(&catalog.markers, &format!("{TABLE}/rows"))?;
    let parsed = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    parsed.with_location_entity_declarations(
        CatalogRecordSelection::All,
        None,
        None,
        |snapshot| {
            assert_marker_inventory(&snapshot.source_inventory);
            assert!(
                matches!(snapshot.availability, DatasetAvailability::Available),
                "the declared source family is available"
            );
            assert!(
                snapshot.coverage.incomplete_fields.is_empty(),
                "typed fields did not lose source coverage"
            );
            assert_eq!(
                &serde_json::to_value(&snapshot.rows)?,
                expected,
                "the selected SDK rows match the catalog projection"
            );
            let [static_row, unknown, delivery] = snapshot.rows.as_slice() else {
                return Err("three independently retained physical rows".into());
            };
            verify_duplicate_owners(static_row, unknown)?;
            let path = format!("{TABLE}/rows/2");
            catalog.assert_row_sources(&path)?;
            verify_tags(delivery, &catalog, &path)?;
            fixture::verify_authored_tag_field(delivery, &catalog, &path)?;
            verify_delivery(delivery, &snapshot)
        },
    )??;
    let schema = jsonschema::validator_for(&p4kx_export::catalog_schema())?;
    if let Err(error) = schema.validate(&catalog.full) {
        return Err(format!("{}: {error}", error.instance_path()).into());
    }
    Ok(())
}

fn verify_duplicate_owners(
    static_row: &LocationEntityDeclaration<'_>,
    other: &LocationEntityDeclaration<'_>,
) -> TestResult {
    let static_type = static_row.entity_type().value().ok_or("static type")?;
    let other_type = other.entity_type().value().ok_or("additional type")?;
    assert!(
        matches!(static_type.kind(), LocationEntityKind::StaticEntity),
        "the static source variant is typed as static"
    );
    assert!(
        matches!(other_type.kind(), LocationEntityKind::Original),
        "the future variant retains its original shape"
    );
    assert!(
        serde_json::to_string(other_type.additional_fields())?.contains("unmodeled"),
        "the future field remains in its source arena"
    );
    assert_eq!(
        static_row.source().guid().value(),
        other.source().guid().value(),
        "duplicate declarations share the original GUID"
    );
    assert_ne!(
        static_row.source().record_index().value(),
        other.source().record_index().value(),
        "duplicate declarations retain distinct physical owners"
    );
    assert!(
        static_row
            .entity_tags()
            .value()
            .ok_or("static tags")?
            .tags()
            .value()
            .ok_or("authored tag list")?
            .is_empty(),
        "the authored empty tag list is distinct from absence"
    );
    Ok(())
}

fn verify_tags(
    row: &LocationEntityDeclaration<'_>,
    catalog: &FixtureCatalogs,
    row_path: &str,
) -> TestResult {
    let tags = row.entity_tags().value().ok_or("tag block")?;
    let [first, null, repeated, dangling] = tags.tags().value().ok_or("tag values")?.as_slice()
    else {
        return Err("original tag array length".into());
    };
    let first_guid = first.value().ok_or("tag link")?.guid();
    let repeated_guid = repeated.value().ok_or("repeated tag link")?.guid();
    let missing = dangling.value().ok_or("dangling tag")?;
    assert_eq!(
        null.state(),
        SourceValueState::Null,
        "the authored null tag slot keeps its position"
    );
    assert_eq!(
        first_guid.value(),
        repeated_guid.value(),
        "repeated tags keep the same authored target"
    );
    let path = format!("{row_path}/entityTags/value/tags/value");
    let original = catalog.contributors(&format!("{path}/0"))?;
    let repeated = catalog.contributors(&format!("{path}/2"))?;
    assert!(
        original
            .iter()
            .map(|used| used.id())
            .ne(repeated.iter().map(|used| used.id())),
        "repeated tag occurrences have independent original contributors"
    );
    assert_eq!(
        missing.guid().value().ok_or("original id")?.to_string(),
        guid(MISSING),
        "a dangling tag retains its authored GUID"
    );
    assert!(
        missing.resolved_index().is_none(),
        "a dangling tag does not acquire a physical target"
    );
    Ok(())
}

fn verify_delivery(
    delivery: &LocationEntityDeclaration<'_>,
    snapshot: &LocationEntityDeclarationSnapshot<'_>,
) -> TestResult {
    let slot = delivery.resource_slot().value().ok_or("resource slot")?;
    assert!(
        slot.resolved_index().is_some(),
        "a compatible resource slot is joined"
    );
    let ty = delivery.entity_type().value().ok_or("delivery type")?;
    let LocationEntityKind::DeliveryTarget {
        delivery_objective_type,
        target_description,
    } = ty.kind()
    else {
        return Err("delivery type".into());
    };
    assert_eq!(
        delivery_objective_type.value(),
        Some(&"FixtureDelivery"),
        "the delivery enum retains its authored value"
    );
    let text = snapshot
        .game_texts
        .iter()
        .find(|text| text.id().value() == target_description.value())
        .ok_or("protected delivery text")?;
    let row = serde_json::to_value(delivery)?;
    assert_eq!(
        at(
            &row,
            "/type/value/targetDescription/containsEncryptedSource"
        )?,
        false,
        "the description reference is sourced from plain DataForge"
    );
    let translations = text.translations().value().ok_or("translated text")?;
    let english = translations
        .get(Language::English.code())
        .ok_or("English translation")?;
    assert_eq!(
        english
            .source_text
            .value()
            .ok_or("original English text")?
            .as_ref(),
        "Resource English",
        "the English translation retains its original text"
    );
    assert_eq!(
        at(
            &serde_json::to_value(&english.source_text)?,
            "/containsEncryptedSource"
        )?,
        true,
        "the translation is sourced separately from encrypted localization"
    );
    assert!(
        snapshot.available_languages.contains(&Language::English),
        "the selected English localization is reported as readable"
    );
    Ok(())
}

#[test]
fn location_entity_sdk_selects_duplicates_and_keeps_empty_filtered_availability() -> TestResult {
    let (_folder, archive) = common::open(&database(), DcbOrigin::Encrypted)?;
    let duplicate = CatalogRecordSelection::Guid(guid(DUPLICATE).parse()?);
    let filter = Filter::new("fixture_future");
    let chosen = with_location_entity_declarations(
        &archive,
        duplicate,
        Some(&filter),
        CatalogLanguageSelection::Selected(&[]),
        None,
        |snapshot| {
            assert_marker_inventory(&snapshot.source_inventory);
            let [row] = snapshot.rows.as_slice() else {
                return Err("one filtered duplicate");
            };
            assert!(
                matches!(
                    row.entity_type().value().ok_or("type")?.kind(),
                    LocationEntityKind::Original
                ),
                "the filter chooses the future variant of the duplicate"
            );
            let json = serde_json::to_value(row).map_err(|_| "serialize selected row")?;
            assert_eq!(
                at(&json, "/type/containsEncryptedSource").map_err(|_| "type origin")?,
                true,
                "the encrypted DataForge is the selected row source"
            );
            row.source()
                .record_index()
                .value()
                .copied()
                .ok_or("physical index")
        },
    )??;
    let unmatched = Filter::new("fixture_not_present");
    with_location_entity_declarations(
        &archive,
        CatalogRecordSelection::RecordIndex(chosen),
        Some(&unmatched),
        CatalogLanguageSelection::AllAvailable,
        None,
        |snapshot| {
            assert_marker_inventory(&snapshot.source_inventory);
            assert!(
                matches!(snapshot.availability, DatasetAvailability::Available),
                "an empty filtered selection still reports a declared family"
            );
            assert!(
                snapshot.rows.is_empty(),
                "the unmatched filter supplies no rows"
            );
            assert!(
                snapshot.available_languages.is_empty(),
                "a read with no rows does not load localization"
            );
        },
    )?;
    Ok(())
}
