// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{DataForgeBuilder, TestInstance, TestType, TestValue};

use super::structures;
use super::{GENERATOR, NEAR, SCRAP};

fn resource(minimum: f32, maximum: f32, container: f32) -> TestValue {
    super::structure(
        TestInstance::new("HaulingOrderContent_Resource")
            .value("resource", super::reference(SCRAP))
            .value("minSCU", super::single(minimum))
            .value("maxSCU", super::single(maximum))
            .value("maxContainerSize", super::single(container)),
    )
}

pub(super) fn database() -> DataForgeBuilder {
    let property = super::orders_property(
        "Volume",
        vec![resource(4.125, 13.0, 0.125), resource(0.0, 0.0, -1.0)],
    );
    let contract = super::contract(NEAR, "Volume", None, super::overrides(vec![property]));
    let handler = TestInstance::new("ContractGeneratorHandler_Career")
        .value("debugName", TestValue::text("Volume_Career"))
        .value("contracts", super::array(vec![super::structure(contract)]));
    structures::structures(DataForgeBuilder::new().version(8), TestType::Single)
        .record(
            super::record(
                GENERATOR,
                "ContractGenerator",
                "Volume_Career",
                "contracts/contractgenerator/volume_career",
            )
            .value("generators", super::array(vec![super::structure(handler)])),
        )
        .record(super::record(
            SCRAP,
            "ResourceType",
            "Scrap",
            "resourcetypedatabase/scrap",
        ))
}
