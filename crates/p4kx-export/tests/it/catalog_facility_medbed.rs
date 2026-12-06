// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::build_catalog;
use p4kx_export::catalog_queries::equipment::FacilityKind;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, equipment,
};
use p4kx_extraction::{Archive, DataForgeEntry, Language, Value as Original};
use p4kx_testkit::{DataForgeBuilder, TestEntity, TestInstance, TestStruct, TestValue};
use serde_json::{Value, json};

use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};
use crate::health_origin_assertions as proof;

#[path = "catalog_facility_medbed_fixture.rs"]
mod fixture;
#[path = "catalog_facility_medbed_labels.rs"]
mod labels;

#[test]
fn medbed_configuration_and_tier_sources_join_at_their_original_occurrences() -> TestResult {
    let (_directory, archive) = common::open(&fixture::database(), DcbOrigin::Encrypted)?;
    verify_original(&archive)?;
    let catalog: Value = serde_json::from_slice(
        build_catalog(&archive, common::options().with_full_provenance())?.json(),
    )?;
    let [component] = proof::rows(&catalog, "/configurations/facilities/rows")? else {
        return Err("one physical MedBed facility component".into());
    };
    check_component(component)?;
    check_surgery_text(&catalog, component)?;
    check_placement(&catalog)?;
    let [configuration] = proof::rows(&catalog, "/definitions/medicalItemTierConfigs/rows")? else {
        return Err("one physical MedicalItemTierConfig definition".into());
    };
    check_configuration(configuration)?;
    jsonschema::validator_for(&p4kx_export::catalog_schema())?
        .validate(&catalog)
        .map_err(|error| format!("schema: {error}"))?;
    proof::closure(&catalog)
}

#[test]
fn facility_sessions_resolve_only_requested_injury_translations() -> TestResult {
    let (_directory, archive) = common::open(&fixture::database(), DcbOrigin::Encrypted)?;
    let entry = DataForgeEntry::read(&archive)?;
    let selection = CatalogRecordSelection::RecordIndex(0);
    let document: Value =
        serde_json::from_slice(build_catalog(&archive, &common::options())?.json())?;
    let catalog = proof::at(&document, "/catalog")?;
    let component = proof::at(catalog, "/configurations/facilities/rows/0")?;
    let id = proof::at(
        component,
        "/surgeryNames/value/headInjuries/value/injuryName/value",
    )?;
    let expected = common::text_row(catalog, "gameTexts", id)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    session.with_facilities(selection, None, |snapshot| {
        check_bilingual_injury_label(&snapshot, expected)
    })??;

    check_selected_language(&archive, selection, id, expected)?;

    let keys_only = |snapshot: equipment::FacilitySnapshot<'_>| -> TestResult {
        assert_eq!(
            snapshot.requested_languages(),
            [],
            "free queries request keys only"
        );
        let rows = serde_json::to_value(snapshot.game_texts())?;
        assert_eq!(
            proof::at(&rows, "/0/id/value")?,
            id,
            "the label must keep its catalog ID"
        );
        assert_eq!(proof::at(&rows, "/0/translations/value")?, &json!({}));
        Ok(())
    };
    equipment::with_facilities(&archive, selection, None, keys_only)??;
    equipment::with_facilities_from(&archive, &entry, selection, None, keys_only)??;
    Ok(())
}

fn check_language_scope(snapshot: &equipment::FacilitySnapshot<'_>, available: &[Language]) {
    assert_eq!(
        snapshot.requested_languages(),
        &[Language::German],
        "the request must retain German"
    );
    assert_eq!(
        snapshot.available_languages(),
        available,
        "only selected beds need translations"
    );
}

fn check_selected_language(
    archive: &Archive,
    selection: CatalogRecordSelection,
    id: &Value,
    expected: &Value,
) -> TestResult {
    let german = CatalogQuerySession::open(
        archive,
        CatalogLanguageSelection::Selected(&[Language::German]),
        None,
    )?;
    let parsed = german.parsed(None)?;
    parsed.with_facilities(selection, None, |snapshot| -> TestResult {
        check_language_scope(&snapshot, &[Language::German]);
        let rows = serde_json::to_value(snapshot.game_texts())?;
        assert_eq!(
            proof::at(&rows, "/0/id/value")?,
            id,
            "the label must keep its catalog ID"
        );
        let translations = proof::at(&rows, "/0/translations/value")?;
        assert_eq!(
            proof::at(translations, "/de/sourceText/value")?,
            "Gemeinsamer Text",
            "the selected German label must resolve"
        );
        assert_eq!(
            proof::at(translations, "/de")?,
            proof::at(expected, "/translations/value/de")?,
            "German text and markers must match the catalog"
        );
        assert_eq!(
            translations.as_object().ok_or("language map")?.len(),
            1,
            "unrequested translations must be absent"
        );
        Ok(())
    })??;
    parsed.with_facilities(CatalogRecordSelection::RecordIndex(1), None, |snapshot| {
        assert!(
            snapshot.rows().is_empty(),
            "the selected Record owns no facility"
        );
        assert!(
            snapshot.game_texts().is_empty(),
            "owners without labels must return no texts"
        );
        check_language_scope(&snapshot, &[]);
    })?;
    Ok(())
}

fn check_bilingual_injury_label(
    snapshot: &equipment::FacilitySnapshot<'_>,
    expected: &Value,
) -> TestResult {
    let [owner] = snapshot.rows() else {
        return Err("one selected Medical Bed owner".into());
    };
    let [bed] = owner.facilities.as_slice() else {
        return Err("one selected Medical Bed".into());
    };
    let names = bed
        .surgery_names()
        .and_then(|field| field.value())
        .ok_or("surgery names")?;
    let head = names.head().value().ok_or("head injuries")?;
    for region in [
        names.torso(),
        names.left_arm(),
        names.right_arm(),
        names.left_leg(),
        names.right_leg(),
    ] {
        assert!(region.value().is_none(), "only head labels are authored");
    }
    assert!(
        head.major().value().is_none(),
        "the head has no major injury label"
    );
    assert!(
        head.deadly().value().is_none(),
        "the head has no deadly injury label"
    );
    let reference = head.injury().value().ok_or("injury reference")?;
    let row = snapshot
        .game_text(reference)
        .ok_or("protected injury label")?;
    assert_eq!(
        snapshot.game_texts().len(),
        1,
        "all references share one injury label"
    );
    assert_eq!(
        &serde_json::to_value(row)?,
        expected,
        "the localized row must match the catalog including markers"
    );
    assert_eq!(
        snapshot.available_languages().len(),
        2,
        "both fixture languages must be available"
    );
    Ok(())
}

const GATEWAY_COUNT: usize = 32;

/// Places a full owner group of gateways before a bed with the same GUID.
fn database_with_gateways() -> DataForgeBuilder {
    const GATEWAY: &str = "TransportGatewayControlPanelParams";
    let mut builder = fixture::schema()
        .structure(TestStruct::new(GATEWAY).parent("DataForgeComponentParams"))
        .record(
            TestEntity::new(
                0x1063_0304,
                "FixtureOrdinaryItem",
                "libs/foundry/records/entities/scitem/fixture/ordinary.xml",
            )
            .attach_type("Misc")
            .record(),
        );
    for index in 0..GATEWAY_COUNT {
        let gateway = TestEntity::new(
            fixture::OWNER,
            format!("FixtureGateway{index}"),
            format!("libs/foundry/records/transportsystem/gatewayperipherals/fixture{index}.xml"),
        )
        .component(TestValue::Struct(TestInstance::new(GATEWAY)));
        builder = builder.record(gateway.record());
    }
    fixture::with_medical_bed(builder)
}

#[test]
fn facility_languages_follow_selected_beds_across_owner_groups() -> TestResult {
    let (_directory, archive) = common::open(&database_with_gateways(), DcbOrigin::Encrypted)?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::German]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    for (index, expected) in [
        (0, None),
        (1, Some(FacilityKind::TransportGatewayControlPanel)),
    ] {
        let selection = CatalogRecordSelection::RecordIndex(index);
        parsed.with_facilities(selection, None, |snapshot| {
            check_language_scope(&snapshot, &[]);
            assert!(
                snapshot.game_texts().is_empty(),
                "owners without labels must return no texts"
            );
            let kinds = snapshot
                .rows()
                .iter()
                .flat_map(|owner| &owner.facilities)
                .map(equipment::Facility::kind);
            assert!(kinds.eq(expected), "wrong facilities for Record {index}");
        })?;
    }

    let shared = CatalogRecordSelection::Guid(common::guid(fixture::OWNER).parse()?);
    for selection in [shared, CatalogRecordSelection::All] {
        parsed.with_facilities(selection, None, |snapshot| -> TestResult {
            let Some((bed, gateways)) = snapshot.rows().split_last() else {
                return Err("expected gateways followed by a Medical Bed".into());
            };
            assert_eq!(gateways.len(), GATEWAY_COUNT);
            for gateway in gateways {
                let [panel] = gateway.facilities.as_slice() else {
                    return Err("expected one panel per gateway".into());
                };
                assert_eq!(panel.kind(), FacilityKind::TransportGatewayControlPanel);
            }
            let [facility] = bed.facilities.as_slice() else {
                return Err("expected one facility on the last owner".into());
            };
            assert_eq!(facility.kind(), FacilityKind::MedBed);
            check_language_scope(&snapshot, &[Language::German]);
            assert_eq!(
                snapshot.game_texts().len(),
                1,
                "all references share one injury label"
            );
            let texts = serde_json::to_value(snapshot.game_texts())?;
            assert_eq!(
                proof::at(&texts, "/0/translations/value/de/sourceText/value")?,
                "Gemeinsamer Text"
            );
            Ok(())
        })??;
    }
    Ok(())
}

fn verify_original(archive: &Archive) -> TestResult {
    let dcb = DataForgeEntry::read(archive)?;
    let forge = dcb.open()?;
    let tree = forge.record(0).ok_or("original fixture owner")?.tree()?;
    let Some(Original::Array(components)) = tree.field("Components") else {
        return Err("original Components array".into());
    };
    let Some(Original::Struct(component)) = components.get(1) else {
        return Err("original physical MedBed slot".into());
    };
    assert_eq!(
        component.type_name(),
        fixture::COMPONENT,
        "original component type"
    );
    assert!(
        matches!(component.field("healInteraction"), Some(Original::Reference(target)) if target.location().is_some()),
        "actual original WeakPointer resolves to an owned interaction"
    );
    let target = component.field("medicalItemTierConfig");
    assert!(
        matches!(target, Some(Original::Reference(target)) if target.record_index() == 1),
        "the actual authoring selector resolves to the original tier Record"
    );
    Ok(())
}

fn check_component(component: &Value) -> TestResult {
    assert_eq!(
        component["kind"], "medBed",
        "one authored MedBed facility type"
    );
    for (key, value) in [
        ("ownerGuid", json!(common::guid(fixture::OWNER))),
        ("ownerRecordIndex", json!(0)),
        ("componentOrdinal", json!(1)),
        ("sourceType", json!(fixture::COMPONENT)),
        ("medBedTier", json!("FixtureTierTwo")),
        ("canRespawnHere", json!(false)),
    ] {
        proof::present(component, key, &value, Some(true))?;
    }
    let selector = proof::at(component, "/medicalItemTierConfig/value")?;
    proof::present(
        selector,
        "guid",
        &json!(common::guid(fixture::TIER_CONFIG)),
        Some(true),
    )?;
    proof::present(selector, "targetRecordIndex", &json!(1), Some(true))?;
    let heal = proof::at(component, "/healInteraction/value")?;
    proof::present(
        heal,
        "recordGuid",
        &json!(common::guid(fixture::OWNER)),
        Some(true),
    )?;
    proof::cell(component, "setRespawnInteraction", "null")?;
    let range = proof::at(component, "/respawnRangeOverride/value")?;
    proof::present(range, "respawnRange", &json!(0), Some(true))?;
    let capacity = proof::at(component, "/resourceRegenerationPerMinute/value")?;
    proof::present(capacity, "microSCU", &json!(12), Some(true))?;
    proof::present(
        component,
        "timeToHeal",
        &json!({"rawBits":"80000000","finite":-0.0}),
        Some(true),
    )?;
    Ok(())
}

fn check_surgery_text(catalog: &Value, component: &Value) -> TestResult {
    let names = proof::at(component, "/surgeryNames/value/headInjuries/value")?;
    let label = proof::cell(names, "injuryName", "present")?;
    let id = proof::at(label, "/value")?;
    let row = common::text_row(catalog, "gameTexts", id)?;
    assert_eq!(
        proof::at(row, "/translations/value/en/sourceText/value")?,
        "Shared text",
        "the authored injury label uses the protected game-text definition"
    );
    Ok(())
}

fn check_placement(catalog: &Value) -> TestResult {
    let [instance] = proof::rows(catalog, "/placements/facilityInstances/rows")? else {
        return Err("one physical MedBed Loadout placement".into());
    };
    proof::present(
        instance,
        "shipGuid",
        &json!(common::guid(fixture::SHIP)),
        Some(true),
    )?;
    assert_eq!(
        proof::at(instance, "/source/position/value/portOrdinals")?,
        &json!([0]),
        "the facility belongs to the original host port"
    );
    let owner = proof::at(instance, "/configurations/0/owner")?;
    proof::present(
        owner,
        "ownerGuid",
        &json!(common::guid(fixture::OWNER)),
        Some(true),
    )?;
    proof::present(owner, "ownerRecordIndex", &json!(0), Some(true))?;
    proof::present(owner, "componentOrdinal", &json!(1), Some(true))?;
    Ok(())
}

fn check_configuration(configuration: &Value) -> TestResult {
    proof::present(
        configuration,
        "guid",
        &json!(common::guid(fixture::TIER_CONFIG)),
        Some(true),
    )?;
    proof::present(configuration, "recordIndex", &json!(1), Some(true))?;
    let tiers = proof::rows(configuration, "/medBedConfigs/value")?;
    assert_eq!(tiers.len(), 3, "duplicate original tier slots survive");
    for (tier, (label, range)) in tiers.iter().zip([
        ("FixtureTierTwo", 0),
        ("FixtureTierOne", 73_001),
        ("FixtureTierTwo", 0),
    ]) {
        let tier = proof::at(tier, "/value")?;
        proof::present(tier, "medBedTier", &json!(label), Some(true))?;
        proof::present(tier, "defaultRespawnRange", &json!(range), Some(true))?;
        let stats = proof::rows(tier, "/statTypesToHeal/value")?;
        assert_eq!(
            stats
                .iter()
                .filter_map(|stat| stat.get("value").and_then(Value::as_str))
                .collect::<Vec<_>>(),
            ["FixtureStatTwo", "FixtureStatOne", "FixtureStatTwo"],
            "all authored stat slots retain their order"
        );
    }
    let consumption = proof::at(configuration, "/resourceConsumption/value")?;
    let resource = proof::at(consumption, "/bedResource/value")?;
    proof::present(
        resource,
        "guid",
        &json!(common::guid(fixture::RESOURCE)),
        Some(true),
    )?;
    let first = proof::at(consumption, "/resourceAmountForSurgeryT1/value")?;
    proof::present(
        first,
        "standardCargoUnits",
        &json!({"rawBits":"3f400000","finite":0.75}),
        Some(true),
    )?;
    let second = proof::at(consumption, "/resourceAmountForSurgeryT2/value")?;
    proof::present(second, "centiSCU", &json!(9), Some(true))?;
    let third = proof::at(consumption, "/resourceAmountForSurgeryT3/value")?;
    assert_eq!(
        third["kind"], "unknownUnit",
        "unknown original cargo unit survives"
    );
    proof::cell(consumption, "resourceAmountForCloning", "null")?;
    Ok(())
}
