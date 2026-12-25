// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::{self, DeclaredEquipmentSnapshot};
use p4kx_export::catalog_queries::shops::{self, ShopInventorySelection};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_export::{CatalogError, CatalogPublicationMode, Kind};
use p4kx_extraction::{Archive, CancelToken, DataForgeEntry, SourceLocation, SourceUseRole};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue,
};
use serde_json::Value;
use tempfile::TempDir;

use crate::commodity_v3_fixture::{self as fixture, DcbOrigin, TestResult};
use crate::health_origin_assertions as proof;
use crate::sdk_fixture_catalogs::{FixtureCatalogs, assert_marker_inventory};

#[path = "equipment_declared_values.rs"]
mod owner_values;

const LANGUAGES: CatalogLanguageSelection<'static> = CatalogLanguageSelection::Selected(&[]);
const ENTITY: &str = "EntityClassDefinition";
const COMPONENT: &str = "DataForgeComponentParams";
const PORTS: &str = "SItemPortContainerComponentParams";
const PORT: &str = "SItemPortDef";
const ATTACHABLE: &str = "SAttachableComponentParams";
const ATTACHMENT: &str = "SItemDefinition";
const SHIP: &str = "libs/foundry/records/entities/spaceships/declared_fixture.xml";
const ITEM: &str = "libs/foundry/records/entities/scitem/fixture/declared_fixture.xml";
const EMPTY: &str = "libs/foundry/records/entities/scitem/fixture/empty_fixture.xml";
const BROKEN: &str = "libs/foundry/records/entities/scitem/fixture/broken_fixture.xml";
const UNRELATED: &str = "libs/foundry/records/entities/commodities/decoy_fixture.xml";
const SHOP: &str = "Data/Scripts/ShopInventories/Inv_DeclaredFixture.json";
const SHARED_GUID: u128 = 0x1165_0001;

#[test]
fn declared_equipment_markers_match_the_two_visitors_and_physical_catalog_owners() -> TestResult {
    let (_directory, archive) = fixture::open(&database(), DcbOrigin::Encrypted)?;
    let targets = [(0, Kind::Ships), (1, Kind::Items), (2, Kind::Items)];
    let session = CatalogQuerySession::open(&archive, LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let expected = reference_declarations(&parsed, &targets)?;
    let mut owners = Vec::new();
    let summary = parsed.visit_declared_equipment(
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            owners.push(verify_declared_owner(snapshot, &expected)?);
            Ok(())
        },
    )?;
    assert_eq!(
        owners, targets,
        "Ships and Items retain physical Record order"
    );
    assert_eq!(
        summary.owner_count(),
        3,
        "empty declarations still retain their owner"
    );
    assert_eq!(
        summary.row_count(),
        3,
        "one row per readable selected owner"
    );
    assert_eq!(
        summary.coverage().unreadable_bodies,
        [3],
        "the unreadable Item counts, while the unrelated Commodity is never opened"
    );
    check_catalog_declarations(&archive, &expected)
}

fn reference_declarations(
    parsed: &ParsedCatalogQueries<'_>,
    targets: &[(u32, Kind)],
) -> TestResult<Vec<(Value, Value)>> {
    let mut expected = Vec::new();
    for &(index, _) in targets {
        let selection = CatalogRecordSelection::RecordIndex(index);
        let mut port_rows = Value::Null;
        let mut attachment_rows = Value::Null;
        let _ = parsed.visit_item_ports(selection, None, |_, snapshot| -> TestResult {
            assert_marker_inventory(&snapshot.source_inventory);
            port_rows = serde_json::to_value(&snapshot.rows)?;
            Ok(())
        })?;
        let _ =
            parsed.visit_attachment_constraints(selection, None, |_, snapshot| -> TestResult {
                assert_marker_inventory(snapshot.source_inventory());
                attachment_rows = serde_json::to_value(snapshot.rows())?;
                Ok(())
            })?;
        expected.push((port_rows, attachment_rows));
    }
    Ok(expected)
}

fn verify_declared_owner(
    snapshot: &DeclaredEquipmentSnapshot<'_>,
    expected: &[(Value, Value)],
) -> TestResult<(u32, Kind)> {
    let [owner] = snapshot.rows() else {
        return Err("one original owner per declared equipment callback".into());
    };
    let index = *owner.source().record_index().value().ok_or("owner index")?;
    let (ports, attachments) = expected
        .get(usize::try_from(index)?)
        .ok_or("expected projections for the physical owner")?;
    assert_marker_inventory(snapshot.source_inventory());
    assert_eq!(
        serde_json::to_value(owner.port_containers())?,
        *ports,
        "authored ports and their encryption markers for Record {index}"
    );
    assert_eq!(
        serde_json::to_value(owner.attachments())?,
        *attachments,
        "authored attachments and their encryption markers for Record {index}"
    );

    let guid = owner.source().guid();
    let expected_guid = if index == 2 {
        SHARED_GUID + 1
    } else {
        SHARED_GUID
    };
    assert_eq!(
        guid.value(),
        Some(&fixture::guid(expected_guid).parse()?),
        "preserve each physical alias of the nominal GUID"
    );
    assert_eq!(
        guid.origin().contains_encrypted_source(),
        Some(true),
        "identity retains its own DataForge encryption marker"
    );

    Ok((index, owner.kind()))
}

#[test]
fn declared_equipment_leaves_unrelated_encrypted_entries_unopened() -> TestResult {
    let (_directory, archive) = archive_without_key()?;
    let before = archive.key_demand().snapshot().unread();
    let selection = CatalogRecordSelection::Guid(fixture::guid(SHARED_GUID).parse()?);
    let summary =
        equipment::visit_declared_equipment(&archive, selection, LANGUAGES, None, |_| {
            Ok::<_, CatalogError>(())
        })?;
    assert_eq!(
        summary.owner_count(),
        2,
        "GUID selection preserves both physical aliases"
    );
    assert_eq!(
        archive.key_demand().snapshot().unread(),
        before,
        "declared equipment must not try to read the shop inventory"
    );
    let shop =
        shops::read_shop_inventories(&archive, ShopInventorySelection::ArchivePath(SHOP), None)?;
    assert_eq!(
        shop.coverage.entries.failed_required_reads, 1,
        "the encrypted shop is a real read failure when requested"
    );
    assert!(
        archive.key_demand().snapshot().unread() > before,
        "the Archive observes a required key only for the explicitly requested shop"
    );
    Ok(())
}

#[test]
fn declared_equipment_stops_after_cancellation_and_callback_errors() -> TestResult {
    let (_directory, archive) = fixture::open(&database(), DcbOrigin::Plain)?;
    let session = CatalogQuerySession::open(&archive, LANGUAGES, None)?;
    let parsed = session.parsed(None)?;
    let cancel = CancelToken::new();
    let mut visits = 0;
    let cancelled =
        parsed.visit_declared_equipment(CatalogRecordSelection::All, Some(&cancel), |_| {
            visits += 1;
            cancel.cancel();
            Ok::<_, CatalogError>(())
        });
    assert!(
        matches!(cancelled, Err(CatalogError::Cancelled)),
        "cancelled visits cannot succeed"
    );
    assert_eq!(visits, 1, "cancellation prevents later callbacks");

    let mut visits = 0;
    let stopped =
        parsed.visit_declared_equipment(CatalogRecordSelection::All, None, |_| -> TestResult {
            visits += 1;
            Err("consumer staging failure".into())
        });
    assert_eq!(
        stopped
            .expect_err("callback failure must interrupt traversal")
            .to_string(),
        "consumer staging failure",
        "the original callback failure survives"
    );
    assert_eq!(visits, 1, "callback failure prevents later callbacks");
    Ok(())
}

fn check_catalog_declarations(archive: &Archive, expected: &[(Value, Value)]) -> TestResult {
    let mut options = fixture::options();
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    let catalogs = FixtureCatalogs::build(archive, &DataForgeEntry::read(archive)?, options)?;
    check_declared_table(
        &catalogs,
        "/configurations/itemPorts/rows",
        expected.iter().map(|(ports, _)| ports),
    )?;
    check_declared_table(
        &catalogs,
        "/configurations/itemAttachmentConstraints/rows",
        expected.iter().map(|(_, attachments)| attachments),
    )
}

fn check_declared_table<'row>(
    catalogs: &FixtureCatalogs,
    path: &str,
    declarations: impl Iterator<Item = &'row Value>,
) -> TestResult {
    let rows = proof::rows(&catalogs.markers, path)?;
    assert_eq!(
        rows.len(),
        2,
        "the two aliased physical owners declare {path}"
    );
    for (index, declaration) in declarations.enumerate() {
        let index = u64::try_from(index)?;
        let scoped = rows.iter().filter(|row| {
            row.pointer("/ownerRecordIndex/value")
                .and_then(Value::as_u64)
                == Some(index)
        });
        assert!(
            scoped.eq(declaration.as_array().ok_or("serialized equipment rows")?),
            "the declaration for physical owner {index} matches the producer at {path}"
        );
    }
    for (ordinal, row) in rows.iter().enumerate() {
        let owner = row
            .pointer("/ownerRecordIndex/value")
            .and_then(Value::as_u64)
            .ok_or("physical declaration index")?;
        catalogs.assert_row_sources(&format!("{path}/{ordinal}"))?;
        let uses = catalogs.contributors(&format!("{path}/{ordinal}/ownerGuid"))?;
        let [header] = uses.as_slice() else {
            return Err("one original use for the declared equipment GUID".into());
        };
        assert_eq!(
            header.role(),
            SourceUseRole::Payload,
            "the declaration GUID is payload"
        );
        assert!(
            matches!(header.location(), SourceLocation::Subresource {namespace, indices, field}
                    if namespace == "dataforgeRecordHeader" && indices.as_slice() == [owner] && field == "guid"),
            "the Full catalog links {path} to physical owner {owner}"
        );
    }
    Ok(())
}

fn archive_without_key() -> TestResult<(TempDir, Archive)> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("declared-equipment.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database().build()))
        .entry(TestEntry::stored(SHOP, r#"{"Inventory":[]}"#).encrypted())
        .write_to(&path)?;
    Ok((directory, Archive::open(path)?))
}

fn database() -> DataForgeBuilder {
    DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new(ENTITY).array("Components", TestType::StrongPointer(COMPONENT.into())),
        )
        .structure(TestStruct::new(COMPONENT))
        .structure(
            TestStruct::new(PORTS)
                .parent(COMPONENT)
                .array("Ports", TestType::Class(PORT.into())),
        )
        .structure(
            TestStruct::new(PORT)
                .field("Name", TestType::String)
                .field("MinSize", TestType::UInt32)
                .field("MaxSize", TestType::UInt32)
                .field("RequiredPortTags", TestType::String),
        )
        .structure(
            TestStruct::new(ATTACHABLE)
                .parent(COMPONENT)
                .field("AttachDef", TestType::Class(ATTACHMENT.into())),
        )
        .structure(
            TestStruct::new(ATTACHMENT)
                .field("Type", TestType::String)
                .field("SubType", TestType::String)
                .field("Size", TestType::UInt32)
                .field("Tags", TestType::String),
        )
        .record(record(SHARED_GUID, "DeclaredShip", SHIP).value(
            "Components",
            TestValue::Array(vec![port_container(), attachment()]),
        ))
        .record(record(SHARED_GUID, "DeclaredItem", ITEM).value(
            "Components",
            TestValue::Array(vec![attachment(), port_container()]),
        ))
        .record(record(SHARED_GUID + 1, "EmptyItem", EMPTY))
        .record(record(SHARED_GUID + 2, "BrokenItem", BROKEN).with_instance_index(u16::MAX))
        .record(
            record(SHARED_GUID + 3, "UnrelatedCommodity", UNRELATED).with_instance_index(u16::MAX),
        )
}

fn record(guid: u128, name: &str, path: &str) -> TestRecord {
    TestRecord::new(guid, ENTITY, format!("{ENTITY}.{name}"), path)
}

fn port_container() -> TestValue {
    let port = || {
        TestValue::Struct(
            TestInstance::new(PORT)
                .value("Name", TestValue::text("mount"))
                .value("MinSize", TestValue::UInt32(1))
                .value("MaxSize", TestValue::UInt32(3))
                .value("RequiredPortTags", TestValue::text("compatible_fixture")),
        )
    };
    TestValue::Struct(
        TestInstance::new(PORTS).value("Ports", TestValue::Array(vec![port(), port()])),
    )
}

fn attachment() -> TestValue {
    let definition = TestInstance::new(ATTACHMENT)
        .value("Type", TestValue::text("PowerPlant"))
        .value("SubType", TestValue::text("FixtureSubtype"))
        .value("Size", TestValue::UInt32(2))
        .value("Tags", TestValue::text("compatible_fixture"));
    TestValue::Struct(
        TestInstance::new(ATTACHABLE).value("AttachDef", TestValue::Struct(definition)),
    )
}
