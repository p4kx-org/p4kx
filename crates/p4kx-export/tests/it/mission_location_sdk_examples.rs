// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    MissionLocationTemplateSnapshot, MissionModuleInput, MissionModuleInputPayload,
};
use p4kx_extraction::{SourceValueState, SourcedValue};
use serde_json::Value;

use super::TestResult;
use crate::health_origin_assertions::at;

pub(super) fn limits(snapshot: &MissionLocationTemplateSnapshot<'_>) -> TestResult {
    let row = snapshot.rows.first().ok_or("template")?;
    assert_eq!(
        row.is_security_network_host().value(),
        Some(&false),
        "original false flag"
    );
    assert!(
        row.entity_cluster_member().value().is_none(),
        "no invented member reference"
    );
    let config = row.configuration().value().ok_or("configuration")?;
    let limits = config.mission_limits().value().ok_or("limits")?;
    assert_eq!(limits.len(), 2, "both physical limits");
    for (limit, maximum) in limits.iter().zip([0, -1]) {
        let limit = limit.value().ok_or("limit")?;
        assert_eq!(
            limit.max_mission_instances().value(),
            Some(&maximum),
            "authored maximum"
        );
        assert_eq!(
            limit.auto_consume_if_player_at_location().value(),
            Some(&false),
            "authored false"
        );
        assert_eq!(
            limit.tag().state(),
            SourceValueState::Null,
            "null Tag reference"
        );
    }
    let manifest = config
        .default_security_network_manifest()
        .value()
        .ok_or("manifest reference")?;
    assert!(
        manifest.resolved_index().is_none(),
        "dangling target supplies no compatible row"
    );
    assert!(
        manifest.guid().value().is_some(),
        "the original target GUID remains typed"
    );
    Ok(())
}

pub(super) fn module(snapshot: &MissionLocationTemplateSnapshot<'_>) -> TestResult {
    let config = snapshot
        .rows
        .first()
        .and_then(|row| row.configuration().value())
        .ok_or("configuration")?;
    let modules = config.mission_modules().value().ok_or("modules")?;
    let module = modules
        .first()
        .and_then(|module| module.value())
        .ok_or("module")?;
    let inputs = module.mission_inputs().value().ok_or("inputs")?;
    module_inputs(inputs)?;
    let properties = module.properties().value().ok_or("properties")?;
    assert_eq!(properties.len(), 2, "both original properties");
    assert_eq!(
        properties
            .get(1)
            .ok_or("original nullable property slot")?
            .value()
            .ok_or("second property")?
            .value()
            .state(),
        SourceValueState::Null,
        "null property payload remains distinct"
    );
    Ok(())
}

fn module_inputs(inputs: &[SourcedValue<MissionModuleInput<'_>>]) -> TestResult {
    assert_eq!(
        inputs.len(),
        8,
        "all seven interpretations and one null slot"
    );
    assert_eq!(
        inputs.get(2).ok_or("original null input slot")?.state(),
        SourceValueState::Null,
        "null input stays in place"
    );
    assert!(
        matches!(
            inputs
                .get(7)
                .ok_or("original base input slot")?
                .value()
                .ok_or("base input")?
                .payload(),
            MissionModuleInputPayload::Base
        ),
        "base input remains distinct from a future authored variant"
    );
    let authored = inputs
        .get(6)
        .ok_or("original future input slot")?
        .value()
        .ok_or("future input")?;
    assert!(
        matches!(authored.payload(), MissionModuleInputPayload::Authored),
        "future concrete variant"
    );
    assert_eq!(
        authored.authored_fields().roots().len(),
        1,
        "future value retained in the arena"
    );
    super::arena::assert_int32(authored.authored_fields(), 4)?;
    Ok(())
}

pub(super) fn classification(snapshot: &MissionLocationTemplateSnapshot<'_>) -> TestResult {
    let [complete, sparse] = snapshot.rows.as_slice() else {
        return Err("two classification rows".into());
    };
    let complete = complete.classification().value().ok_or("classification")?;
    for reference in [
        complete.location_class(),
        complete.location_function(),
        complete.location_size(),
    ] {
        let reference = reference.value().ok_or("reference")?;
        assert!(
            reference.resolved_index().is_some(),
            "compatible physical target"
        );
        assert!(
            reference.record_path().value().is_some(),
            "typed target path"
        );
        assert!(
            reference.target_type().value().is_some(),
            "typed target type"
        );
    }
    let sparse = sparse
        .classification()
        .value()
        .ok_or("sparse classification")?;
    assert_eq!(
        sparse.location_class().state(),
        SourceValueState::Null,
        "original null selector"
    );
    assert!(
        sparse
            .location_size()
            .value()
            .ok_or("dangling size")?
            .resolved_index()
            .is_none(),
        "dangling has no compatible target"
    );
    Ok(())
}

pub(super) fn tags(snapshot: &MissionLocationTemplateSnapshot<'_>, full: &[Value]) -> TestResult {
    let (index, row) = snapshot
        .rows
        .iter()
        .enumerate()
        .find(|(_, row)| row.names().value().is_some_and(|names| !names.is_empty()))
        .ok_or("template with original names")?;
    let names = row.names().value().ok_or("original name collection")?;
    assert_eq!(names.len(), 3, "name occurrences preserved");
    let tags = row.tags().value().ok_or("general tags")?;
    let dangling = tags
        .last()
        .and_then(|tag| tag.dangling_guid_source())
        .ok_or("dangling GUID source")?;
    assert!(
        dangling.value().is_some(),
        "full original GUID cell remains accessible"
    );
    let original = full.get(index).ok_or("matching physical location row")?;
    assert!(
        at(
            original,
            &format!("/tags/value/{}/danglingGuid/sourceUsesRefs", tags.len() - 1)
        )?
        .as_array()
        .is_some_and(|uses| !uses.is_empty()),
        "dangling operand has original evidence in the Full Catalog",
    );
    let reference = names
        .first()
        .and_then(SourcedValue::value)
        .ok_or("original first name variant")?
        .display_name
        .value()
        .ok_or("protected name reference")?;
    assert!(
        snapshot.game_text(reference).is_some(),
        "the referenced protected text is in the same snapshot"
    );
    Ok(())
}

pub(super) fn entity_cluster(snapshot: &MissionLocationTemplateSnapshot<'_>) -> TestResult {
    let row = snapshot
        .rows
        .first()
        .ok_or("template with a cluster selector")?;
    let reference = row
        .entity_cluster_member()
        .value()
        .ok_or("original cluster reference")?;
    let guid = reference.guid();
    let guid = guid.value().ok_or("original cluster target GUID")?;
    assert_eq!(
        guid.to_string(),
        crate::commodity_v3_fixture::guid(super::fixture::CLUSTER),
        "the nullable getter preserves the exact authored reference"
    );
    Ok(())
}
