// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{
    DataForgeBuilder, TestEntity, TestLoadout, TestLoadoutEntry, TestPort, entity_schema,
};

use crate::build::original_input::ship_pool_test_input;
use crate::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
};

const SHARED: u128 = 2;
const UNIQUE: u128 = 3;

#[test]
fn each_port_keeps_its_authored_selector_and_ambiguity() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = fixture();
    ship_pool_test_input::with_input(&bytes, Vec::new(), |archive, _, forge, _| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let selection = CatalogRecordSelection::RecordIndex(0);
        for snapshot in [
            parsed.read_loadouts(selection, None)?,
            parsed.loadout_source_witness(selection)?,
        ] {
            let [owner] = snapshot.rows.as_slice() else {
                return Err("one selected owner".into());
            };
            let [class, reference, by_class, by_guid, unknown, empty] = owner.ports() else {
                return Err("six declared or authored ports".into());
            };
            assert_eq!(class.authored_item_class(), Some("aCmE_Rack"));
            assert_eq!(class.authored_item_reference(), None);
            assert!(
                class.ambiguous_item_target(),
                "two distinct class candidates"
            );
            assert_eq!(reference.authored_item_class(), None);
            assert_eq!(
                reference.authored_item_reference(),
                Some(forge.record(1).ok_or("shared")?.guid())
            );
            assert!(
                reference.ambiguous_item_target(),
                "two physical occurrences"
            );
            assert_eq!(by_class.authored_item_class(), Some("acme_module"));
            assert!(!by_class.ambiguous_item_target(), "only its GUID is shared");
            assert_eq!(
                by_guid.authored_item_reference(),
                Some(forge.record(2).ok_or("unique")?.guid())
            );
            assert!(!by_guid.ambiguous_item_target(), "only its class is shared");
            assert_eq!(unknown.authored_item_class(), Some("Missing"));
            assert_eq!(unknown.unresolved(), Some("unknown_class"));
            assert!(!unknown.ambiguous_item_target(), "unmatched class");
            assert_eq!(empty.authored_item_class(), None);
            assert_eq!(empty.authored_item_reference(), None);
            assert!(!empty.ambiguous_item_target(), "empty declared port");
        }
        Ok(())
    })
}

fn fixture() -> Vec<u8> {
    let item = |id, name: &str| {
        TestEntity::new(
            id,
            name,
            format!("libs/foundry/records/entities/scitem/ships/{name}_{id}.xml"),
        )
    };
    let owner = item(1, "ACME_Owner")
        .port(TestPort::new("empty"))
        .loadout(TestLoadout::Manual(vec![
            TestLoadoutEntry::class("class", "aCmE_Rack"),
            TestLoadoutEntry::reference("reference", SHARED),
            TestLoadoutEntry::class("distinct_class", "acme_module"),
            TestLoadoutEntry::reference("distinct_reference", UNIQUE),
            TestLoadoutEntry::class("unknown", "Missing"),
        ]));
    entity_schema(DataForgeBuilder::new())
        .record(owner.record())
        .record(item(SHARED, "ACME_Rack").record())
        .record(item(UNIQUE, "ACME_Rack").record())
        .record(item(SHARED, "ACME_Module").record())
        .build()
}
