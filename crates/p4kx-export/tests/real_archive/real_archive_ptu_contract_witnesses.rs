// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::{DataForge, DataForgeEntry, Guid, Record, StructValue, Value};
use serde::Deserialize;

use crate::real_archive_auto_spawns::original::Locations;
use crate::real_archive_catalog_table_parity::TestResult;
use crate::real_archive_scoped_equipment_sdk::equipment_input::with_archive;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Witnesses {
    build: String,
    boards: Vec<BoardWitness>,
    reward: RewardWitness,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BoardWitness {
    guid: String,
    path: String,
    provider_slot: usize,
    visible_contracts: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RewardWitness {
    generator_guid: String,
    generator_path: String,
    handler_index: usize,
    contract_index: usize,
    template_guid: String,
    result_slot: usize,
    item_guid: String,
    item_path: String,
}

#[test]
#[ignore = "PTU Archive: configure the Archive, build and P4KX_PTU_CONTRACT_WITNESSES"]
fn installed_ptu_noticeboards_and_compact_item_reward_match_original_records() -> TestResult {
    let json = std::env::var("P4KX_PTU_CONTRACT_WITNESSES")
        .map_err(|_| "configure P4KX_PTU_CONTRACT_WITNESSES with the witness JSON")?;
    let witnesses: Witnesses = serde_json::from_str(&json)?;
    if witnesses.boards.is_empty() {
        return Err("configure at least one original noticeboard witness".into());
    }
    with_archive(|archive| {
        assert_eq!(
            archive.build().ok_or("Archive build")?.change_number(),
            witnesses.build.as_str(),
            "The archive build must match the nominated contract witnesses"
        );
        let entry = DataForgeEntry::read(archive)?;
        let forge = entry.open()?;
        let session = CatalogQuerySession::from_entry(
            archive,
            &entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )?;
        let parsed = session.parsed(None)?;
        verify_noticeboards(&forge, &parsed, &witnesses.boards)?;
        verify_item_reward(&forge, &parsed, &witnesses.reward)
    })
}

fn verify_noticeboards(
    forge: &DataForge<'_>,
    parsed: &ParsedCatalogQueries<'_>,
    witnesses: &[BoardWitness],
) -> TestResult {
    for witness in witnesses {
        let slot = u32::try_from(witness.provider_slot)?;
        let owner = exact_record(forge, &witness.guid, &witness.path, "EntityClassDefinition")?;
        let tree = owner.tree()?;
        let provider = structure(slot_at(tree.root(), "Components", witness.provider_slot)?)?;
        assert_eq!(
            provider.type_name(),
            "EntityComponentMissionBoardUIProvider",
            "The nominated component must be an original mission board provider"
        );
        assert!(
            matches!(
                provider.field("visibleContracts"),
                Some(Value::Int32(value)) if *value == witness.visible_contracts
            ),
            "The original provider's visibleContracts must match the witness"
        );
        let selection = CatalogRecordSelection::RecordIndex(owner.index());
        parsed.with_mission_boards(selection, None, |snapshot| -> TestResult {
            let board = snapshot
                .rows()
                .iter()
                .find(|row| row.owner().component_ordinal().value() == Some(&slot))
                .ok_or("published Notice board provider")?;
            assert_eq!(
                board.owner().record_index().value(),
                Some(&owner.index()),
                "The mission board row must retain the physical owner index"
            );
            assert_eq!(
                board.owner().guid().value().map(|guid| guid.get()),
                Some(owner.guid()),
                "The mission board row must retain the original owner GUID"
            );
            assert_eq!(
                board.visible_contracts().value(),
                Some(&witness.visible_contracts),
                "The mission board row must preserve the authored visibleContracts"
            );
            Ok(())
        })??;
    }
    Ok(())
}

fn verify_item_reward(
    forge: &DataForge<'_>,
    parsed: &ParsedCatalogQueries<'_>,
    witness: &RewardWitness,
) -> TestResult {
    let owner = exact_record(
        forge,
        &witness.generator_guid,
        &witness.generator_path,
        "ContractGenerator",
    )?;
    let item = exact_record(
        forge,
        &witness.item_guid,
        &witness.item_path,
        "EntityClassDefinition",
    )?;
    let (parent, ordinal) = original_reward(owner, item.guid(), witness)?;
    let detailed = detailed_item_reward(parsed, owner, parent, ordinal)?;
    let selection = CatalogRecordSelection::RecordIndex(owner.index());
    parsed.with_contract_summaries(selection, None, |summaries| -> TestResult {
        let row = summaries
            .rows
            .iter()
            .find(|row| {
                row.guid.value().map(|guid| guid.get()) == Some(parent)
                    && row.sub_contract_guid.value().is_none()
            })
            .ok_or("compact parent contract")?;
        assert_eq!(
            row.source_record_index,
            owner.index(),
            "The compact parent contract must retain its physical generator index"
        );
        assert_eq!(
            serde_json::to_value(&row.item_reward_results)?,
            detailed.links,
            "The compact and detailed parent contracts must retain the same item reward links"
        );
        let link = row
            .item_reward_results
            .iter()
            .filter_map(|cell| cell.value().copied())
            .find(|link| link.value_index() == ordinal)
            .ok_or("the compact item reward link")?;
        let reward = summaries
            .item_reward(row, link)
            .ok_or("the compact typed reward")?;
        let entity = reward.entity_class().value().ok_or("reward Entity link")?;
        assert_eq!(
            (entity.guid().value(), entity.resolved_index()),
            (Some(&item.guid()), Some(item.index())),
            "The compact reward must retain the authored GUID and resolve to the physical item"
        );
        assert_eq!(
            serde_json::to_value(reward)?,
            detailed.row,
            "The compact item reward must match the detailed typed reward"
        );
        Ok(())
    })?
}

struct DetailedItemReward {
    links: serde_json::Value,
    row: serde_json::Value,
}

fn detailed_item_reward(
    parsed: &ParsedCatalogQueries<'_>,
    owner: Record<'_>,
    parent: Guid,
    ordinal: u64,
) -> TestResult<DetailedItemReward> {
    let selection = CatalogRecordSelection::RecordIndex(owner.index());
    parsed.with_contracts(selection, None, |detailed| {
        let row = detailed
            .rows
            .iter()
            .find(|row| {
                row.base.guid.value().map(|guid| guid.get()) == Some(parent)
                    && row.base.sub_contract_guid.value().is_none()
            })
            .ok_or("canonical parent contract")?;
        assert_eq!(
            row.base.source.record_index(),
            owner.index(),
            "The detailed parent contract must retain its physical generator index"
        );
        let definition = detailed
            .generators
            .iter()
            .find(|definition| definition.header().record_index().value() == Some(&owner.index()))
            .ok_or("physical Generator definition")?;
        let reward = definition
            .item_reward_results()
            .iter()
            .find(|reward| reward.source().value_index() == ordinal)
            .ok_or("the exact authored item result")?;
        Ok(DetailedItemReward {
            links: serde_json::to_value(&row.base.item_reward_results)?,
            row: serde_json::to_value(reward)?,
        })
    })?
}

fn original_reward(
    owner: Record<'_>,
    item: Guid,
    witness: &RewardWitness,
) -> TestResult<(Guid, u64)> {
    let tree = owner.tree()?;
    let handler = structure(slot_at(tree.root(), "generators", witness.handler_index)?)?;
    let contract = structure(slot_at(handler, "contracts", witness.contract_index)?)?;
    let Some(Value::Guid(parent)) = contract.field("id") else {
        return Err("the original contract GUID is absent".into());
    };
    let Some(Value::Reference(template)) = contract.field("template") else {
        return Err("the original template link is absent".into());
    };
    assert_eq!(
        template.guid(),
        witness.template_guid.parse::<Guid>()?,
        "The original contract must link to the nominated template"
    );
    let results = structure(
        contract
            .field("contractResults")
            .ok_or("original result block")?,
    )?;
    let slot = slot_at(results, "contractResults", witness.result_slot)?;
    let result = structure(slot)?;
    assert_eq!(
        result.type_name(),
        "ContractResult_Item",
        "The nominated original contract result must be an item reward"
    );
    let Some(Value::Reference(rewarded_item)) = result.field("entityClass") else {
        return Err("the authored item reward link is absent".into());
    };
    assert_eq!(
        rewarded_item.guid(),
        item,
        "The original item reward must link to the nominated item"
    );
    let ordinal = Locations::read(tree.root()).ordinal(slot)?;
    Ok((*parent, u64::try_from(ordinal)?))
}

fn exact_record<'forge>(
    forge: &'forge DataForge<'_>,
    guid: &str,
    path: &str,
    family: &str,
) -> TestResult<Record<'forge>> {
    let mut records = forge.records_by_guid(guid.parse()?);
    let record = records.next().ok_or("expected physical Record")?;
    if records.next().is_some() || record.record_path()? != path || record.type_name()? != family {
        return Err(
            "the selected Record must match the unique expected GUID, path and type".into(),
        );
    }
    Ok(record)
}

fn slot_at<'tree, 'source>(
    owner: &'tree StructValue<'source>,
    field: &str,
    slot: usize,
) -> TestResult<&'tree Value<'source>> {
    let Some(Value::Array(values)) = owner.field(field) else {
        return Err(format!("expected the original {field} array").into());
    };
    values
        .get(slot)
        .ok_or_else(|| format!("expected the original {field}[{slot}]").into())
}

fn structure<'tree, 'source>(
    value: &'tree Value<'source>,
) -> TestResult<&'tree StructValue<'source>> {
    let Value::Struct(structure) = value else {
        return Err("expected the original structure".into());
    };
    Ok(structure)
}
