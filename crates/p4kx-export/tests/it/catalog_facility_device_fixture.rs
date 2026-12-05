// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{DataForgeBuilder, TestEntity, TestInstance, TestRecord, TestStruct, TestValue};

pub(super) const CRAFTER: &str = "CrafterComponentParams";
const GATEWAY: &str = "TransportGatewayControlPanelParams";

pub(super) fn schema() -> DataForgeBuilder {
    p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .structure(TestStruct::new(CRAFTER).parent("DataForgeComponentParams"))
        .structure(TestStruct::new(GATEWAY).parent("DataForgeComponentParams"))
}

pub(super) fn panel(id: u128, path: &str) -> TestRecord {
    TestEntity::new(id, "FixtureInterior", path)
        .attach_type("ControlPanel")
        .component(TestValue::Struct(TestInstance::new(GATEWAY)))
        .component(TestValue::Struct(TestInstance::new(CRAFTER)))
        .record()
}
