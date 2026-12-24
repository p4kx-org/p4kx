// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ptr;

use p4kx_extraction::{Archive, CancelToken, EvidenceMode, EvidenceStatus, Language};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestInstance, TestPort, TestRecord,
    TestStruct, TestType, TestValue,
};
use serde::Serialize;
use serde_json::Value;

use super::super::interactions::InteractionConfiguration;
use super::super::owner_groups::OWNER_GROUP_SIZE;
use crate::CatalogError;
use crate::build::original_input::test_support::TestResult;
use crate::catalog_queries::equipment::{EquipmentSnapshot, markers};
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
    RecordValues, SourcePayload,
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
const DISTINCT_OWNER: usize = OWNER_GROUP_SIZE + 1;
const EXTENSION: &str = "fixtureExtension";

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
    with_database(&database(), check)
}

fn with_database(
    fixtures: &DataForgeBuilder,
    check: impl FnOnce(&ParsedCatalogQueries<'_>) -> TestResult,
) -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("equipment.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", fixtures.build()))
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

#[test]
fn interaction_snapshots_share_equal_arenas_across_owner_groups() -> TestResult {
    let mut fixtures = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8)).structure(
        TestStruct::new(KIOSK)
            .parent(COMPONENT)
            .field(EXTENSION, TestType::Bool),
    );
    for index in 0..=DISTINCT_OWNER {
        let kiosk =
            TestInstance::new(KIOSK).value(EXTENSION, TestValue::Bool(index == DISTINCT_OWNER));
        fixtures = fixtures.record(
            TestEntity::new(
                u128::try_from(index)? + 1,
                format!("Kiosk{index}"),
                format!("libs/foundry/records/entities/scitem/fixture/kiosk{index}.xml"),
            )
            .attach_type("Misc")
            .component(TestValue::Struct(kiosk))
            .record(),
        );
    }
    with_database(&fixtures, |parsed| {
        parsed.with_interactions(ALL, None, |view| {
            check_arenas(view.rows(), EvidenceMode::Checked)
        })??;
        parsed.values_only().with_interactions(ALL, None, |view| {
            check_arenas(&view.rows, EvidenceMode::ValuesOnly)
        })?
    })
}

fn check_arenas(rows: &[InteractionConfiguration<'_>], mode: EvidenceMode) -> TestResult {
    assert_eq!(
        rows.len(),
        DISTINCT_OWNER + 1,
        "one kiosk per physical owner"
    );
    let first = rows
        .first()
        .ok_or("missing first kiosk")?
        .source()
        .additional_fields();
    for (index, row) in rows.iter().enumerate() {
        let owner = u32::try_from(index)?;
        assert_eq!(
            row.owner().record_index().value(),
            Some(&owner),
            "physical owner order"
        );
        let fields = row.source().additional_fields();
        let ([root], [_]) = (fields.roots(), fields.values()) else {
            return Err("expected one additional field and one value per kiosk".into());
        };
        assert_eq!(
            root.name().value(),
            Some(&EXTENSION),
            "retained kiosk extension"
        );
        assert_eq!(root.name().origin().evidence_mode(), mode, "root evidence");
        let node = fields
            .value(root.value())
            .ok_or("missing extension value")?;
        assert_eq!(
            node.value().origin().evidence_mode(),
            mode,
            "extension evidence"
        );
        let Some(SourcePayload::Boolean { value }) = node.value().value() else {
            return Err("expected a Boolean kiosk extension".into());
        };
        assert_eq!(
            *value,
            index == DISTINCT_OWNER,
            "original payload for kiosk {index}"
        );
        assert!(
            ptr::eq(first.roots(), fields.roots()),
            "identical root declarations for kiosk {index}"
        );
        assert_eq!(
            ptr::eq(first.values(), fields.values()),
            index != DISTINCT_OWNER,
            "only equal values may share storage for kiosk {index}"
        );
    }
    Ok(())
}
