// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Compare optional equipment views with independently decoded components on selected owners.

use p4kx_export::catalog_queries::{
    AuthoredField, CatalogGuid, CatalogLanguageSelection, CatalogQuerySession,
    CatalogRecordSelection, ParsedCatalogQueries, SourceWeakReference, SourceWeakTarget,
};
use p4kx_extraction::{
    Archive, DataForge, DataForgeEntry, Location, RecordTree, SourceEncryption, SourceValueState,
    StructValue, Value,
};
use serde::Serialize;
use serde_json::{Value as Json, json};

use crate::real_archive_catalog_table_parity::TestResult;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification;

const LIVE: &str = "13220821";
const PTU: &str = "13359551";

#[test]
#[ignore = "installed Archive: set expected Build and exact carryable and headwear Record paths"]
fn optional_equipment_matches_physical_owners() -> TestResult {
    let mut receipts = None;
    equipment_input::with_archive(|archive| {
        receipts = Some(compare(archive)?);
        Ok(())
    })?;
    let (summary, owners) = receipts.ok_or("missing equipment comparison")?;
    real_archive_verification::print_line(&format!("optionalEquipmentVerified={summary}"));
    real_archive_verification::print_line(&format!("optionalEquipmentOwners={owners}"));
    Ok(())
}

fn compare(archive: &Archive) -> TestResult<(Json, Json)> {
    let build = archive.build().ok_or("installed build identity")?;
    let entry = DataForgeEntry::read(archive)?;
    let encrypted = match entry.origin().encryption() {
        SourceEncryption::Encrypted => Some(true),
        SourceEncryption::Unencrypted => Some(false),
        _ => return Err("unknown DataForge encryption state".into()),
    };
    let forge = entry.open()?;
    let carryable = owner(&forge, "P4KX_CARRYABLE_RECORD")?;
    let resolved = owner(&forge, "P4KX_CARRYABLE_RESOLVED_RECORD")?;
    assert_ne!(
        carryable.record_index(),
        resolved.record_index(),
        "select two different physical carryables"
    );
    let clothing = owner(&forge, "P4KX_HEAD_WEAR_RECORD")?;
    let session = CatalogQuerySession::from_entry(
        archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let parsed = session.parsed(None)?;
    let positive = compare_links(&parsed, &resolved, encrypted)?;
    let selected = compare_links(&parsed, &carryable, encrypted)?;
    let head = compare_head_wear(&parsed, &clothing, encrypted)?;
    positive.require(SourceValueState::Present)?;
    verify_witnesses(build.change_number(), &resolved, &carryable, &selected)?;
    let identity = [
        build.change_number(),
        build.version(),
        build.branch(),
        build.build_id(),
    ];
    Ok(receipts(identity, &positive, &selected, &head))
}

fn verify_witnesses(
    change: &str,
    resolved: &RecordTree<'_>,
    carryable: &RecordTree<'_>,
    selected: &LinkWitness,
) -> TestResult {
    let expected = match change {
        LIVE => SourceValueState::Present,
        PTU => SourceValueState::Null,
        _ => return Ok(()),
    };
    if resolved.record_path()
        != "libs/foundry/records/entities/scitem/consumables/orbgn_none_consumable_keycard"
        || carryable.record_path()
            != "libs/foundry/records/entities/scitem/consumables/fps_consumable_keycard_dcd_access"
    {
        return Err("select the documented comparison keycards for this Build".into());
    }
    selected.require(expected)
}

fn receipts(
    identity: [&str; 4],
    positive: &LinkWitness,
    selected: &LinkWitness,
    head: &Json,
) -> (Json, Json) {
    let states = positive.states().into_iter().chain(selected.states());
    let present = states
        .clone()
        .filter(|state| *state == SourceValueState::Present)
        .count();
    let total = states.count();
    let summary = json!({
        "build": identity,
        "carryLinks": total,
        "resolved": present,
        "null": total - present,
        "clothingFields": 2,
    });
    let owners = json!({
        "build": identity,
        "resolvedCarryable": positive,
        "carryable": selected,
        "headWear": head,
    });
    (summary, owners)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LinkWitness {
    record_index: u32,
    component_ordinal: u32,
    equipped_to_suit_state: SourceValueState,
    equip_to_itemport_interaction: SourceValueState,
    off_hand_equip_to_itemport_interaction: SourceValueState,
}

impl LinkWitness {
    const fn states(&self) -> [SourceValueState; 3] {
        [
            self.equipped_to_suit_state,
            self.equip_to_itemport_interaction,
            self.off_hand_equip_to_itemport_interaction,
        ]
    }

    fn require(&self, expected: SourceValueState) -> TestResult {
        if self.states() != [expected; 3] {
            return Err(
                "unexpected equip state or interaction pattern for the selected Build".into(),
            );
        }
        Ok(())
    }
}

fn compare_links(
    parsed: &ParsedCatalogQueries<'_>,
    carryable: &RecordTree<'_>,
    encrypted: Option<bool>,
) -> TestResult<LinkWitness> {
    parsed.with_interactions(
        CatalogRecordSelection::RecordIndex(carryable.record_index()),
        None,
        |snapshot| -> TestResult<LinkWitness> {
            let mut matches = snapshot
                .rows()
                .iter()
                .filter_map(|row| row.carryable_equip().map(|equip| (row.owner(), equip)));
            let (owner, equip) = matches.next().ok_or("missing carryable component")?;
            if matches.next().is_some() {
                return Err("ambiguous carryable component".into());
            }
            let record_index = carryable.record_index();
            assert_eq!(
                owner.record_index().value(),
                Some(&record_index),
                "the row belongs to the requested carryable"
            );
            let component_ordinal = *owner
                .component_ordinal()
                .value()
                .ok_or("carryable ordinal")?;
            let raw = component(carryable, component_ordinal)?;
            assert_eq!(
                raw.type_name(),
                "SEntityComponentCarryableParams",
                "the ordinal identifies the carryable component"
            );
            let states = equip
                .states()
                .into_value()
                .ok_or("carryable state container")?;
            let Some(Value::Struct(parent)) = raw.field("carryableStatesParams") else {
                return Err("original state container".into());
            };
            Ok(LinkWitness {
                record_index,
                component_ordinal,
                equipped_to_suit_state: check_link(
                    parent.field("equippedToSuitState"),
                    states.equipped_to_suit_state(),
                    encrypted,
                )?,
                equip_to_itemport_interaction: check_link(
                    raw.field("equipToItemportInteraction"),
                    equip.equip_to_item_port_interaction(),
                    encrypted,
                )?,
                off_hand_equip_to_itemport_interaction: check_link(
                    raw.field("offHandEquipToItemportInteraction"),
                    equip.off_hand_equip_to_item_port_interaction(),
                    encrypted,
                )?,
            })
        },
    )?
}

fn compare_head_wear(
    parsed: &ParsedCatalogQueries<'_>,
    clothing: &RecordTree<'_>,
    encrypted: Option<bool>,
) -> TestResult<Json> {
    parsed.with_clothing(
        CatalogRecordSelection::RecordIndex(clothing.record_index()),
        None,
        |snapshot| -> TestResult<Json> {
            let [row] = snapshot.rows() else {
                return Err("one selected clothing component".into());
            };
            assert_eq!(
                row.owner().record_index().value(),
                Some(&clothing.record_index()),
                "the row belongs to the requested clothing owner"
            );
            let ordinal = *row
                .owner()
                .component_ordinal()
                .value()
                .ok_or("clothing ordinal")?;
            let raw = component(clothing, ordinal)?;
            let (tag, mask) = original_head_wear(raw)?;
            let head = row.head_wear().into_value().flatten().ok_or("headwear")?;
            let hair = head.hair_tag();
            let facial = head.mask_facial_hair();
            assert_eq!(
                hair.into_value(),
                Some(tag),
                "the original hair option survives"
            );
            assert_eq!(
                hair.contains_encrypted_source(),
                encrypted,
                "the hair marker matches the entry"
            );
            assert_eq!(
                facial.into_value(),
                Some(mask),
                "the original facial hair flag survives"
            );
            assert_eq!(
                facial.contains_encrypted_source(),
                encrypted,
                "the mask marker matches the entry"
            );
            Ok(json!({
                "recordIndex": clothing.record_index(),
                "componentOrdinal": ordinal,
                "hairTag": hair.source_state(),
                "maskFacialHair": facial.source_state(),
            }))
        },
    )?
}

fn original_head_wear<'source>(raw: &StructValue<'source>) -> TestResult<(&'source str, bool)> {
    assert_eq!(
        raw.type_name(),
        "SCItemClothingParams",
        "the ordinal identifies the clothing component"
    );
    let Some(Value::Struct(kind)) = raw.field("Type") else {
        return Err("original clothing type".into());
    };
    assert_eq!(
        kind.type_name(),
        "ClothingTypeHeadWear",
        "the witness selects the concrete headwear type"
    );
    let Some(Value::Enum(tag)) = kind.field("HairTag") else {
        return Err("original hair option".into());
    };
    let Some(Value::Bool(mask)) = kind.field("maskFacialHair") else {
        return Err("original mask flag".into());
    };
    Ok((*tag, *mask))
}

fn owner<'source>(
    forge: &'source DataForge<'source>,
    variable: &str,
) -> TestResult<RecordTree<'source>> {
    let path = std::env::var(variable)?;
    let mut matches = forge
        .records()
        .filter(|record| record.record_path() == Ok(path.as_str()));
    let record = matches.next().ok_or("missing selected equipment owner")?;
    if matches.next().is_some() || record.type_name()? != "EntityClassDefinition" {
        return Err("one physical entity per path required".into());
    }
    Ok(record.tree()?)
}

fn component<'row, 'source>(
    tree: &'row RecordTree<'source>,
    ordinal: u32,
) -> TestResult<&'row StructValue<'source>> {
    let Some(Value::Array(components)) = tree.field("Components") else {
        return Err("original Components array".into());
    };
    let slot = usize::try_from(ordinal)?;
    let Some(Value::Struct(raw)) = components.get(slot) else {
        return Err("original component instance".into());
    };
    Ok(raw)
}

fn check_link(
    original: Option<&Value<'_>>,
    actual: AuthoredField<'_, '_, &SourceWeakReference<'_>>,
    encrypted: Option<bool>,
) -> TestResult<SourceValueState> {
    assert_eq!(
        actual.contains_encrypted_source(),
        encrypted,
        "the original link marker matches the entry"
    );
    match original {
        Some(Value::Null) => {
            assert_eq!(
                actual.source_state(),
                Some(SourceValueState::Null),
                "explicit null is preserved"
            );
            Ok(SourceValueState::Null)
        }
        Some(Value::Reference(reference)) => {
            let target = actual.into_value().ok_or("resolved weak link")?;
            assert_eq!(
                target.target_record_index().value(),
                Some(&reference.record_index()),
                "the target Record position matches"
            );
            assert_eq!(
                target.record_guid().value().copied().map(CatalogGuid::get),
                Some(reference.guid()),
                "the target Record GUID matches"
            );
            assert_eq!(
                target.record_path().value().copied(),
                Some(reference.record_path()),
                "the target Record path matches"
            );
            assert_eq!(
                target.instance_steps(),
                reference.location().map(Location::steps),
                "the complete ordered instance position matches"
            );
            let (SourceWeakTarget::Record { source_type: kind }
            | SourceWeakTarget::Instance {
                source_type: kind, ..
            }) = target.target()
            else {
                return Err("unexpected weak link target".into());
            };
            assert_eq!(
                kind.value().copied(),
                Some(reference.type_name()),
                "the concrete target type matches"
            );
            Ok(SourceValueState::Present)
        }
        _ => Err("expected a resolved or explicitly null original weak link".into()),
    }
}
