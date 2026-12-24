// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DefinitionStatus,
    MineableBreakable, with_mineable_breakables, with_mineable_breakables_from,
};
use p4kx_extraction::{CancelToken, DataForgeEntry, SourceValueState};
use p4kx_testkit::{DataForgeBuilder, TestInstance, TestStruct, TestType, TestValue};

use super::{DUPLICATE, entity, pointer, record, schema};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};

const COMPONENT: &str = "BreakableComponentParams";
const REPLACEMENT: &str = "BreakableEntityClassParams";
const TARGET: u128 = DUPLICATE + 2;

fn component(count: i32, replacement: TestValue) -> TestValue {
    TestValue::Struct(
        TestInstance::new(COMPONENT)
            .value("numPiecesOverride", TestValue::Int32(count))
            .value("entityClassOverride", replacement),
    )
}

fn wrapper(link: TestValue) -> TestValue {
    TestValue::Struct(TestInstance::new(REPLACEMENT).value("entityClass", link))
}

fn database() -> DataForgeBuilder {
    let slots = vec![
        TestValue::Null,
        component(-1, TestValue::Null),
        component(0, wrapper(TestValue::Null)),
        component(25, wrapper(TestValue::Reference(TARGET))),
        component(20, wrapper(TestValue::Reference(TARGET + 1))),
    ];
    with_slots(slots)
}

fn with_slots(slots: Vec<TestValue>) -> DataForgeBuilder {
    schema(DataForgeBuilder::new().version(8))
        .structure(TestStruct::new(REPLACEMENT).field(
            "entityClass",
            TestType::ReferenceTo("EntityClassDefinition".to_owned()),
        ))
        .structure(
            TestStruct::new(COMPONENT)
                .parent("DataForgeComponentParams")
                .field("numPiecesOverride", TestType::Int32)
                .field("entityClassOverride", pointer(REPLACEMENT)),
        )
        .record(entity(DUPLICATE, "FixtureRock", slots))
        .record(entity(DUPLICATE, "FixtureEmpty", Vec::new()))
        .record(record(
            TARGET,
            "EntityClassDefinition",
            "FixtureCrystal",
            "synthetic/crystal",
        ))
}

#[test]
fn values_keep_all_signed_overrides_and_replacement_states() -> TestResult {
    let (_folder, archive) = common::open(&database(), DcbOrigin::Plain)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::AllAvailable, None)?;
    let parsed = session.parsed(None)?;
    let aliases = CatalogRecordSelection::Guid(common::guid(DUPLICATE).parse()?);
    parsed.with_mineable_breakables(aliases, None, |checked| -> TestResult {
        parsed
            .values_only()
            .with_mineable_breakables(aliases, None, |values| {
                crate::catalog_mineable_sdk::values::check(&checked, &values)
            })?
    })??;
    Ok(())
}

#[test]
fn a_physical_selector_keeps_the_mineable_owner_policy() -> TestResult {
    let database = database().record(entity(
        TARGET + 2,
        "Fixture_Dev_Rock",
        vec![component(7, TestValue::Null)],
    ));
    let (_folder, archive) = common::open(&database, DcbOrigin::Plain)?;
    for (selection, expected) in [
        (CatalogRecordSelection::All, 2),
        (CatalogRecordSelection::RecordIndex(3), 0),
    ] {
        with_mineable_breakables(&archive, selection, None, |snapshot| {
            assert_eq!(snapshot.rows().len(), expected, "only admitted owners");
            assert_eq!(
                snapshot.coverage().skipped_leftovers,
                1,
                "the development owner remains visible in coverage"
            );
        })?;
    }
    Ok(())
}

#[test]
fn physical_slots_keep_signed_counts_pointer_states_and_markers() -> TestResult {
    for (origin, encrypted) in [(DcbOrigin::Plain, false), (DcbOrigin::Encrypted, true)] {
        let (_folder, archive) = common::open(&database(), origin)?;
        with_mineable_breakables(
            &archive,
            CatalogRecordSelection::All,
            None,
            |snapshot| -> TestResult {
                let [rock, empty] = snapshot.rows() else {
                    return Err("only the two physical mineable owners belong to this query".into());
                };
                assert!(
                    empty.breakables.is_empty(),
                    "a readable owner may have no overrides"
                );
                assert_eq!(
                    rock.component_slots.value(),
                    Some(&5),
                    "include null component slots"
                );
                let [absent, null_ref, resolved, dangling] = rock.breakables.as_slice() else {
                    return Err("all four physical components must survive".into());
                };
                for ((slot, count), row) in [(1, -1), (2, 0), (3, 25), (4, 20)]
                    .into_iter()
                    .zip(&rock.breakables)
                {
                    assert_eq!(row.source_position.value(), Some(&slot), "original slot");
                    assert_eq!(
                        row.num_pieces_override.value(),
                        Some(&count),
                        "raw signed count"
                    );
                    let marker = row.num_pieces_override.origin();
                    assert_eq!(
                        marker.contains_encrypted_source(),
                        Some(encrypted),
                        "immediate marker"
                    );
                    assert!(
                        marker.source_uses_refs().is_empty(),
                        "the SDK omits detailed origins"
                    );
                }
                verify_nulls(absent, null_ref)?;
                verify_links(resolved, dangling, encrypted)
            },
        )??;
    }
    Ok(())
}

#[test]
fn broken_replacement_keeps_the_count_and_marks_only_its_owner() -> TestResult {
    let invalid = TestValue::Raw([u32::MAX.to_le_bytes(), 0_u32.to_le_bytes()].concat());
    let db = with_slots(vec![component(7, invalid), component(0, TestValue::Null)]);
    let (_folder, archive) = common::open(&db, DcbOrigin::Plain)?;
    with_mineable_breakables(
        &archive,
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            assert_eq!(
                snapshot.coverage().incomplete_fields,
                [0],
                "only the malformed owner is incomplete"
            );
            let [owner, _] = snapshot.rows() else {
                return Err("both owners survive".into());
            };
            let [bad, next] = owner.breakables.as_slice() else {
                return Err("both slots survive".into());
            };
            assert_eq!(
                bad.num_pieces_override.value(),
                Some(&7),
                "independent signed count survives"
            );
            assert_eq!(
                bad.entity_class_override.state(),
                SourceValueState::Unreadable,
                "malformed pointer"
            );
            assert_eq!(
                next.entity_class_override.state(),
                SourceValueState::Null,
                "explicit null survives"
            );
            Ok(())
        },
    )?
}

#[test]
fn cancellation_prevents_delivery() -> TestResult {
    let (_folder, archive) = common::open(&database(), DcbOrigin::Plain)?;
    let cancel = CancelToken::new();
    cancel.cancel();
    let mut delivered = false;
    let result =
        with_mineable_breakables(&archive, CatalogRecordSelection::All, Some(&cancel), |_| {
            delivered = true;
        });
    assert!(
        matches!(result, Err(CatalogError::Cancelled)),
        "propagate cancellation"
    );
    assert!(!delivered, "no partial snapshot on cancellation");
    Ok(())
}

#[test]
fn selectors_preserve_aliases_and_isolate_the_physical_record() -> TestResult {
    let (_folder, archive) = common::open(&database(), DcbOrigin::Plain)?;
    let entry = DataForgeEntry::read(&archive)?;
    let guid = CatalogRecordSelection::Guid(common::guid(DUPLICATE).parse()?);
    let rows = with_mineable_breakables_from(&archive, &entry, guid, None, |snapshot| {
        serde_json::to_value(snapshot.rows())
    })??;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let repeated =
        session.with_mineable_breakables(guid, None, |s| serde_json::to_value(s.rows()))??;
    assert_eq!(
        repeated, rows,
        "session and decoded Entry return identical markers"
    );
    let parsed = session.parsed(None)?;
    for index in 0..=2 {
        let selected = parsed.with_mineable_breakables(
            CatalogRecordSelection::RecordIndex(index),
            None,
            |s| serde_json::to_value(s.rows()),
        )??;
        let expected: Vec<_> = rows.get(usize::try_from(index)?).into_iter().collect();
        assert_eq!(
            selected,
            serde_json::to_value(expected)?,
            "physical selection {index}"
        );
    }
    Ok(())
}

fn verify_nulls(absent: &MineableBreakable, null_ref: &MineableBreakable) -> TestResult {
    assert_eq!(
        absent.entity_class_override.state(),
        SourceValueState::Null,
        "null wrapper"
    );
    let empty = null_ref
        .entity_class_override
        .value()
        .ok_or("present wrapper")?;
    assert_eq!(
        empty.entity_class.state(),
        SourceValueState::Null,
        "null inner Reference"
    );

    Ok(())
}

fn verify_links(
    resolved: &MineableBreakable,
    dangling: &MineableBreakable,
    encrypted: bool,
) -> TestResult {
    let link = resolved
        .entity_class_override
        .value()
        .and_then(|x| x.entity_class.value())
        .ok_or("resolved link")?;
    assert!(
        matches!(link.status(), DefinitionStatus::Present),
        "resolved status"
    );
    assert_eq!(
        link.target_record_index().value(),
        Some(&2),
        "external target index"
    );
    assert_eq!(
        link.guid().origin().contains_encrypted_source(),
        Some(encrypted),
        "link marker"
    );
    let missing = dangling
        .entity_class_override
        .value()
        .and_then(|x| x.entity_class.value())
        .ok_or("dangling link")?;
    assert!(
        matches!(missing.status(), DefinitionStatus::Dangling),
        "unresolved target"
    );
    assert!(
        missing.guid().value().is_some(),
        "the original GUID survives"
    );
    assert!(
        missing.target_record_index().value().is_none(),
        "no invented physical index"
    );

    Ok(())
}

#[test]
fn undeclared_overrides_are_distinct_from_null_pointers() -> TestResult {
    let database = schema(DataForgeBuilder::new().version(8))
        .structure(
            TestStruct::new(COMPONENT)
                .parent("DataForgeComponentParams")
                .field("other", TestType::Int32),
        )
        .record(entity(
            DUPLICATE,
            "NoOverrides",
            vec![TestValue::Struct(TestInstance::new(COMPONENT))],
        ));
    let (_folder, archive) = common::open(&database, DcbOrigin::Plain)?;
    with_mineable_breakables(
        &archive,
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            let [row] = snapshot.rows() else {
                return Err("one owner".into());
            };
            let [entry] = row.breakables.as_slice() else {
                return Err("one component".into());
            };
            assert_eq!(
                entry.num_pieces_override.state(),
                SourceValueState::Absent,
                "no count declaration"
            );
            assert_eq!(
                entry.entity_class_override.state(),
                SourceValueState::Absent,
                "no wrapper declaration"
            );
            Ok(())
        },
    )?
}
