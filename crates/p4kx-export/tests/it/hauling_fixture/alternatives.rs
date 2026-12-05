// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Repeated property declarations and type changes in the hauling fixture.

use p4kx_testkit::{TestInstance, TestRecord, TestValue};

use super::{
    ALTERNATIVE_TEMPLATE, ALTERNATIVES, GOLD, SCRAP, array, contract, flag_property,
    orders_property, overrides, record, resource_content, structure,
};

pub(super) fn handler() -> TestInstance {
    let properties = vec![
        flag_property("Changed"),
        orders_property("Mixed", vec![resource_content(GOLD, 3, 3, -1)]),
        flag_property("Mixed"),
        orders_property("Mixed", vec![resource_content(SCRAP, 4, 4, -1)]),
    ];
    let contract = contract(
        ALTERNATIVES,
        "Haul_Alternatives",
        Some(ALTERNATIVE_TEMPLATE),
        overrides(properties),
    );
    TestInstance::new("ContractGeneratorHandler_Career")
        .value("debugName", TestValue::text("Alternatives_Career"))
        .value("contracts", array(vec![structure(contract)]))
}

pub(super) fn template() -> TestRecord {
    record(
        ALTERNATIVE_TEMPLATE,
        "ContractTemplate",
        "alternatives",
        "contracts/contracttemplates/alternatives",
    )
    .value(
        "contractProperties",
        array(vec![
            orders_property("Changed", vec![resource_content(GOLD, 1, 1, -1)]),
            orders_property("Mixed", vec![resource_content(GOLD, 2, 2, -1)]),
            orders_property("Repeated", vec![resource_content(SCRAP, 5, 5, -1)]),
            orders_property("Repeated", vec![resource_content(GOLD, 6, 6, -1)]),
        ]),
    )
}
