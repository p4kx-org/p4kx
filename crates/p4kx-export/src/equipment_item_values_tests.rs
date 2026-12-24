// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Archive, CancelToken, EvidenceMode, EvidenceStatus, Language};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestInstance, TestPort, TestRecord,
    TestStruct, TestType, TestValue,
};
use serde::Serialize;
use serde_json::Value;

use crate::CatalogError;
use crate::build::original_input::test_support::TestResult;
use crate::catalog_queries::equipment::{EquipmentSnapshot, markers};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
    RecordValues,
};
use crate::catalog_read::original::OriginalValueFact;

const ALL: CatalogRecordSelection = CatalogRecordSelection::All;
const COMPONENT: &str = "DataForgeComponentParams";
const KIOSK: &str = "KioskInteractionEntityComponentParams";
const PURCHASE: &str = "SCItemPurchasableParams";
const METADATA: &str = "SEntityComponentObjectMetadataParams";
const RECOVERY: &str = "ItemRecoveryConfigurationParams";
const ECONOMY: &str = "ItemRecoveryEconomyParams";
const INVALID_AMMO: u32 = 3;

fn entity(name: &str) -> TestRecord {
    TestEntity::new(
        1,
        name,
        format!("libs/foundry/records/entities/scitem/fixture/{name}.xml"),
    )
    .port(TestPort::new("left"))
    .port(TestPort::new("right"))
    .attach_type("WeaponPersonal")
    .size(2)
    .component(TestValue::Struct(
        TestInstance::new(KIOSK).value("supportWalkToAlignInVR", TestValue::Bool(true)),
    ))
    .component(TestValue::Struct(
        TestInstance::new(METADATA).value("hasLocalBounds", TestValue::Bool(false)),
    ))
    .component(TestValue::Struct(
        TestInstance::new(PURCHASE)
            .value("displayName", TestValue::text("@label"))
            .value("displayType", TestValue::text("@type")),
    ))
    .record()
}

fn database() -> DataForgeBuilder {
    let ammo = |name| {
        TestRecord::new(
            2,
            "AmmoParams",
            format!("AmmoParams.{name}"),
            format!("libs/foundry/records/ammoparams/{name}.xml"),
        )
    };
    p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .structure(
            TestStruct::new(KIOSK)
                .parent(COMPONENT)
                .field("supportWalkToAlignInVR", TestType::Bool),
        )
        .structure(
            TestStruct::new(METADATA)
                .parent(COMPONENT)
                .field("hasLocalBounds", TestType::Bool),
        )
        .structure(
            TestStruct::new(PURCHASE)
                .parent(COMPONENT)
                .field("displayName", TestType::Locale)
                .field("displayType", TestType::Locale),
        )
        .structure(
            TestStruct::new("AmmoParams")
                .field("displayName", TestType::Locale)
                .field("speed", TestType::Single),
        )
        .structure(TestStruct::new(ECONOMY))
        .structure(
            TestStruct::new(RECOVERY)
                .field("economyParams", TestType::StrongPointer(ECONOMY.to_owned())),
        )
        .record(entity("one"))
        .record(entity("two"))
        .record(
            ammo("round")
                .value("displayName", TestValue::text("@label"))
                .value("speed", TestValue::Single(42.5)),
        )
        .record(ammo("broken").with_instance_index(u16::MAX))
        .record(
            TestRecord::new(
                3,
                RECOVERY,
                "Recovery",
                "libs/foundry/records/entitlementpolicies/recovery.xml",
            )
            .value("economyParams", TestValue::Null),
        )
}

fn with_records(check: impl FnOnce(&ParsedCatalogQueries<'_>) -> TestResult) -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("equipment.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database().build()))
        .entry(TestEntry::stored(
            Language::English.global_ini_path(),
            b"label=Title\ntype=Type\n",
        ))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let languages = [Language::English, Language::German];
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&languages),
        None,
    )?;
    check(&session.parsed(None)?)
}

fn projected(values: &RecordValues<'_, impl Serialize>) -> TestResult<Value> {
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "explicitly unassessed values"
    );
    assert!(
        !values.rows.is_empty(),
        "fixture must exercise the row decoder"
    );
    Ok(serde_json::to_value((
        &values.rows,
        &values.public_names,
        &values.game_texts,
    ))?)
}

fn compare(checked: impl Serialize, actual: &Value) -> TestResult {
    markers::check(&[checked], &[actual])
}

fn compare_equipment(
    checked: &EquipmentSnapshot<'_, impl Serialize>,
    actual: &Value,
) -> TestResult {
    compare(
        (checked.rows(), checked.public_names(), checked.game_texts()),
        actual,
    )
}

fn projected_definitions(rows: &RecordValues<'_, impl Serialize>) -> TestResult<Value> {
    assert_eq!(rows.rows.len(), 2, "both physical aliases");
    assert_eq!(
        rows.available_languages,
        [Language::English],
        "available translation"
    );
    assert_eq!(rows.public_names.len(), 1, "shared public name");
    assert_eq!(rows.game_texts.len(), 1, "shared display type");
    projected(rows)
}

#[test]
fn equipment_values_keep_aliases_and_texts_without_observing_successful_fields() -> TestResult {
    with_records(|parsed| {
        let before = OriginalValueFact::observation_count();
        let values = parsed.values_only();
        let definitions =
            values.with_item_definitions(ALL, None, |rows| projected_definitions(&rows))??;
        let attachments =
            values.with_attachment_constraints(ALL, None, |rows| projected(&rows))??;
        let bounds = values.with_item_bounds(ALL, None, |rows| projected(&rows))??;
        let ports = values.with_item_ports(ALL, None, |rows| {
            assert_eq!(rows.rows.len(), 2, "both physical port owners");
            assert_eq!(
                rows.requested_languages,
                parsed.languages(),
                "requested languages"
            );
            projected(&rows)
        })??;
        let interactions = values.with_interactions(ALL, None, |rows| projected(&rows))??;
        let ammo = values.with_ammo_definitions(ALL, None, |rows| {
            assert_eq!(
                rows.selection.unreadable_bodies,
                [INVALID_AMMO],
                "unreadable ammunition body"
            );
            projected(&rows)
        })??;
        let after = OriginalValueFact::observation_count();
        assert_eq!(
            before, after,
            "values must skip optional field observations"
        );
        parsed
            .with_item_definitions(ALL, None, |view| compare_equipment(&view, &definitions))??;
        parsed.with_attachment_constraints(ALL, None, |view| {
            compare_equipment(&view, &attachments)
        })??;
        parsed.with_item_bounds(ALL, None, |view| compare_equipment(&view, &bounds))??;
        parsed.with_item_ports(ALL, None, |view| {
            compare((view.rows, view.public_names, Vec::<Value>::new()), &ports)
        })??;
        parsed.with_interactions(ALL, None, |view| compare_equipment(&view, &interactions))??;
        parsed.with_ammo_definitions(ALL, None, |view| {
            assert_eq!(
                view.coverage().unreadable_bodies,
                [INVALID_AMMO],
                "checked body failure"
            );
            compare_equipment(&view, &ammo)
        })??;
        assert!(
            OriginalValueFact::observation_count() > after,
            "checked queries still observe fields"
        );
        Ok(())
    })
}

#[test]
fn recovery_preserves_declared_null_without_observing_the_declaration() -> TestResult {
    with_records(|parsed| {
        let before = OriginalValueFact::observation_count();
        let state = parsed.values_only().with_item_recovery(ALL, None, |view| {
            assert_eq!(view.rows.len(), 1, "one physical policy");
            let params = &view.rows[0].economy.economy_params;
            assert_eq!(
                params.origin().evidence_mode(),
                EvidenceMode::ValuesOnly,
                "unassessed declaration"
            );
            params.state()
        })?;
        assert_eq!(
            OriginalValueFact::observation_count(),
            before,
            "no declaration selectors"
        );
        parsed.with_item_recovery(ALL, None, |view| -> TestResult {
            let params = view
                .economy
                .ok_or("selected recovery economy")?
                .economy_params;
            assert_eq!(params.state(), state, "declared null preserved");
            assert_eq!(
                params.origin().evidence_mode(),
                EvidenceMode::Checked,
                "checked declaration"
            );
            Ok(())
        })??;
        assert!(
            OriginalValueFact::observation_count() > before,
            "checked target declaration"
        );
        Ok(())
    })
}

#[test]
fn values_respect_cancellation_before_and_after_callbacks() -> TestResult {
    with_records(|parsed| {
        let cancel = CancelToken::new();
        let values = parsed.values_only();
        let result = values.with_item_ports(ALL, Some(&cancel), |_| cancel.cancel());
        assert!(
            matches!(result, Err(CatalogError::Cancelled)),
            "callback cancellation"
        );
        let result: Result<(), CatalogError> =
            values.with_item_recovery(ALL, Some(&cancel), |_| panic!("already cancelled"));
        assert!(
            matches!(result, Err(CatalogError::Cancelled)),
            "cancelled before selection"
        );
        Ok(())
    })
}
