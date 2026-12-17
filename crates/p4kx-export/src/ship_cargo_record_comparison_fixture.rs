// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{
    DataForgeBuilder, TestCapacity, TestEntity, TestLoadout, TestLoadoutEntry, TestPort,
};

const INVENTORY: u128 = 1;
const GRID: u128 = 2;
const CARRIER: u128 = 3;
const INERT: u128 = 4;
pub(super) const MASKED: u32 = 4;
pub(super) const CONTROL: u32 = 5;
pub(super) const XML_HOST: u32 = 6;
pub(super) const ANCESTOR: &str = "synthetic/cargo-ancestor.xml";
const DEFAULT_CARRIER: u128 = 8;
pub(super) const SHIFTED_HOST: u32 = 8;
pub(super) const EMPTY_HOST: u32 = 9;
pub(super) const EXTRA: &str = "synthetic/cargo-sibling.xml";
pub(super) const SUPPRESS: &str = "synthetic/cargo-suppress.xml";

fn entity(guid: u128, class: &str) -> TestEntity {
    TestEntity::new(
        guid,
        class,
        format!("libs/foundry/records/entities/spaceships/{class}.xml"),
    )
}

pub(super) fn data() -> Vec<u8> {
    let carrier = || TestLoadoutEntry::reference("bay", CARRIER);
    let host =
        |guid, class| entity(guid, class).port(TestPort::new("Suppressed").default_item(GRID));
    let records = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .record(p4kx_testkit::closed_container_record(
            INVENTORY,
            "cargo",
            TestCapacity::Centi(125),
        ))
        .record(
            entity(GRID, "Grid")
                .attach_type("CargoGrid")
                .container(INVENTORY)
                .record(),
        )
        .record(
            entity(CARRIER, "Carrier")
                .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::reference(
                    "pad", GRID,
                )]))
                .record(),
        )
        .record(entity(INERT, "Inert").attach_type("WeaponGun").record())
        .record(
            host(5, "Masked")
                .loadout(TestLoadout::Manual(vec![
                    TestLoadoutEntry::empty("SUPPRESSED"),
                    carrier().loadout(TestLoadout::Manual(vec![TestLoadoutEntry::reference(
                        "PAD", INERT,
                    )])),
                ]))
                .record(),
        )
        .record(
            host(6, "Control")
                .loadout(TestLoadout::Manual(vec![carrier()]))
                .record(),
        )
        .record(
            entity(7, "NestedHost")
                .loadout(TestLoadout::Xml(ANCESTOR.to_owned()))
                .record(),
        );
    xml_hosts(records).build()
}

fn xml_hosts(records: DataForgeBuilder) -> DataForgeBuilder {
    records
        .record(
            entity(DEFAULT_CARRIER, "DefaultCarrier")
                .port(TestPort::new("freight").default_item(GRID))
                .loadout(TestLoadout::Manual(vec![TestLoadoutEntry::reference(
                    "prior", GRID,
                )]))
                .record(),
        )
        .record(
            entity(9, "ShiftedHost")
                .loadout(TestLoadout::Manual(vec![
                    TestLoadoutEntry::reference("bay", DEFAULT_CARRIER)
                        .loadout(TestLoadout::Xml(EXTRA.to_owned())),
                ]))
                .record(),
        )
        .record(
            entity(10, "EmptyHost")
                .port(TestPort::new("bay").default_item(GRID))
                .loadout(TestLoadout::Xml(SUPPRESS.to_owned()))
                .record(),
        )
}
