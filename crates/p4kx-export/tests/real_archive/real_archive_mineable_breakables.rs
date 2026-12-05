// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Compare every admitted mineable component and its physical replacement link with DataForge.

use std::collections::BTreeSet;
use std::env;

use p4kx_export::Kind;
use p4kx_export::catalog_queries::{
    self as queries, CatalogRecordCoverage, CatalogRecordReference, CatalogRecordSelection,
    DatasetAvailability, DefinitionStatus, MineableBreakable, MineableBreakablesSnapshot,
};
use p4kx_extraction::{
    Archive, DataForge, DataForgeEntry, ProvenanceMode, SourceEncryption, SourceValueState,
    SourcedValue, StructValue, Value as Original, ValueError,
};
use serde_json::{Value, json};

use crate::real_archive_catalog_table_parity::{self as parity, TestResult};
use crate::real_archive_marker_sequence::{self as markers, MarkerSequence};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification;

const COMPONENT: &str = "BreakableComponentParams";
const ANCHOR_BUILD: &str = "13359551";

#[test]
#[ignore = "installed Archive: compare the mining SDK with the original component slots and targets"]
fn installed_mineable_breakables_match_physical_components() -> TestResult {
    let mut checked = None;
    equipment_input::with_archive(|archive| {
        let entry = DataForgeEntry::read(archive)?;
        let forge = entry.open()?;
        let encrypted = match entry.origin().encryption() {
            SourceEncryption::Encrypted => true,
            SourceEncryption::Unencrypted => false,
            _ => return Err("the original DataForge encryption state is unknown".into()),
        };
        let claim = queries::with_mineable_breakables_from(
            archive,
            &entry,
            CatalogRecordSelection::All,
            None,
            |snapshot| -> TestResult<Value> {
                let claim = capture(archive, &snapshot)?;
                check_original(&forge, encrypted, &snapshot)?;
                Ok(claim)
            },
        )??;
        checked = Some(claim);
        Ok(())
    })?;
    let claim = checked.ok_or("missing physical comparison")?;
    real_archive_verification::print_line(&format!("mineableBreakablesExpected={claim}"));
    Ok(())
}

#[test]
#[ignore = "installed Archive: verify the mining SDK alone against the matching physical comparison"]
fn installed_mineable_breakables_marker_cold_query() -> TestResult {
    let expected: Value = serde_json::from_str(&env::var("P4KX_MINEABLE_BREAKABLES_EXPECTED")?)?;
    equipment_input::with_archive(|archive| {
        let actual = queries::with_mineable_breakables(
            archive,
            CatalogRecordSelection::All,
            None,
            |snapshot| capture(archive, &snapshot),
        )??;
        if actual != expected {
            return Err("the isolated mineable query differs from its physical comparison".into());
        }
        Ok(())
    })?;
    real_archive_verification::print_line(&format!("mineableBreakablesVerified={expected}"));
    Ok(())
}

fn capture(archive: &Archive, snapshot: &MineableBreakablesSnapshot<'_>) -> TestResult<Value> {
    let build = archive.build().ok_or("missing mineable Build")?;
    if snapshot.build() != Some(build)
        || !matches!(snapshot.availability(), DatasetAvailability::Available)
        || !snapshot.public_names().is_empty()
        || !snapshot.game_texts().is_empty()
    {
        return Err(
            "expected the complete mineable family for the exact Build without text joins".into(),
        );
    }
    parity::require_marker_inventory(snapshot.source_inventory())?;
    let owners = coverage("owners", snapshot.coverage())?;
    let dependencies = coverage("dependencies", snapshot.dependency_coverage())?;
    let mut components = 0_usize;
    let mut positive = 0_usize;
    let mut resolved = 0_usize;
    let mut unresolved = 0_usize;
    let mut empty = 0_usize;
    check_order(snapshot)?;
    for row in snapshot.rows() {
        empty += usize::from(row.breakables.is_empty());
        for component in &row.breakables {
            components += 1;
            positive += usize::from(
                component
                    .num_pieces_override
                    .value()
                    .is_some_and(|count| *count > 0),
            );
            if let Some(link) = component
                .entity_class_override
                .value()
                .and_then(|class| class.entity_class.value())
            {
                if matches!(link.status(), DefinitionStatus::Present) {
                    resolved += 1;
                } else {
                    unresolved += 1;
                }
            }
        }
    }
    let sequence = MarkerSequence::from_rows(snapshot.rows())?.record_value(
        "with_mineable_breakables",
        markers::identity(build),
        snapshot.coverage().skipped_leftovers,
    )?;
    Ok(json!({
        "sequence": sequence, "owners": owners, "dependencies": dependencies,
        "ownersWithoutComponents": empty, "components": components, "positiveOverrides": positive,
        "resolvedLinks": resolved, "unresolvedLinks": unresolved,
        "withoutReference": components - resolved - unresolved,
    }))
}

fn check_order(snapshot: &MineableBreakablesSnapshot<'_>) -> TestResult {
    let mut previous = None;
    for row in snapshot.rows() {
        let key = (
            row.source
                .guid()
                .value()
                .ok_or("missing mineable GUID")?
                .to_string(),
            *row.source
                .record_index()
                .value()
                .ok_or("missing mineable index")?,
        );
        if previous.as_ref().is_some_and(|prior| prior >= &key) {
            return Err("mineable owners must be in unique GUID and physical index order".into());
        }
        previous = Some(key);
    }
    Ok(())
}

fn coverage(scope: &str, coverage: &CatalogRecordCoverage) -> TestResult<Value> {
    let counts = json!({
        "skippedLeftovers": coverage.skipped_leftovers,
        "unreadableHeaders": coverage.unreadable_headers.len(),
        "unreadableBodies": coverage.unreadable_bodies.len(),
        "incompleteFields": coverage.incomplete_fields.len(),
    });
    if !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
        || !coverage.incomplete_fields.is_empty()
    {
        return Err(format!("incomplete mineable {scope} coverage {counts}").into());
    }
    Ok(counts)
}

fn original_owners(forge: &DataForge<'_>) -> TestResult<(BTreeSet<u32>, usize)> {
    let rule = Kind::MineableEntities
        .rule()
        .ok_or("mineable selection rule")?;
    let mut owners = BTreeSet::new();
    let mut skipped = 0_usize;
    for record in forge.records() {
        if record.type_name()? != rule.type_name || !rule.matches_path(record.record_path()?) {
            continue;
        }
        if p4kx_export::is_kind_leftover(
            Kind::MineableEntities,
            record.record_path()?,
            record.name()?,
        ) {
            skipped += 1;
        } else {
            owners.insert(record.index());
        }
    }
    Ok((owners, skipped))
}

fn check_original(
    forge: &DataForge<'_>,
    encrypted: bool,
    snapshot: &MineableBreakablesSnapshot<'_>,
) -> TestResult {
    let (mut owners, skipped) = original_owners(forge)?;
    let mut anchors = Anchors::default();
    for row in snapshot.rows() {
        let index = *required(row.source.record_index(), encrypted)?;
        if !owners.remove(&index) {
            return Err("unexpected or repeated physical mineable owner".into());
        }
        let tree = forge
            .record(index)
            .ok_or("missing mineable owner")?
            .tree()?;
        if *required(&row.source.guid(), encrypted)? != tree.guid()
            || *required(row.source.record_path(), encrypted)? != tree.record_path()
            || *required(row.source.source_type(), encrypted)? != tree.type_name()
        {
            return Err("mineable owner header differs from its physical Record".into());
        }
        let slots: &[Original<'_>] = match tree.field("Components") {
            Some(Original::Array(slots))
                if *required(&row.component_slots, encrypted)? == u32::try_from(slots.len())? =>
            {
                slots
            }
            Some(Original::Null) if row.component_slots.state() == SourceValueState::Null => &[],
            None if row.component_slots.state() == SourceValueState::Absent => &[],
            _ => return Err("mineable component slot state or count differs".into()),
        };
        let mut reported = row.breakables.iter();
        for (ordinal, slot) in slots.iter().enumerate() {
            let Original::Struct(original) = slot else {
                continue;
            };
            if original.type_name() != COMPONENT {
                continue;
            }
            let component = reported.next().ok_or("missing breakable occurrence")?;
            check_component(original, component, ordinal, encrypted)?;
            anchors.observe(tree.record_path(), component);
        }
        if reported.next().is_some() {
            return Err("unexpected extra breakable occurrence".into());
        }
    }
    if !owners.is_empty() || skipped != snapshot.coverage().skipped_leftovers {
        return Err("mineable owner selection or leftover count differs from the original".into());
    }
    if snapshot
        .build()
        .is_some_and(|build| build.change_number() == ANCHOR_BUILD)
        && !(anchors.glacosite && anchors.feynmaline)
    {
        return Err("missing ground vehicle replacement anchor on the reference Build".into());
    }
    Ok(())
}

fn required<T>(field: &SourcedValue<T>, encrypted: bool) -> TestResult<&T> {
    let origin = field.origin();
    if origin.provenance_mode() != ProvenanceMode::MarkersOnly
        || !origin.source_uses_refs().is_empty()
        || !origin.source_set_complete()
        || origin.contains_encrypted_source() != Some(encrypted)
    {
        return Err("a mineable field lacks its precise DataForge marker".into());
    }
    field
        .value()
        .ok_or_else(|| "missing required mineable field".into())
}

fn check_component(
    original: &StructValue<'_>,
    component: &MineableBreakable,
    ordinal: usize,
    encrypted: bool,
) -> TestResult {
    if *required(&component.source_position, encrypted)? != u32::try_from(ordinal)? {
        return Err("a breakable occurrence lost its original slot".into());
    }
    match original.field("numPiecesOverride") {
        Some(Original::Int32(value))
            if required(&component.num_pieces_override, encrypted)? == value => {}
        None if component.num_pieces_override.state() == SourceValueState::Absent => {}
        Some(Original::Null) if component.num_pieces_override.state() == SourceValueState::Null => {
        }
        _ => return Err("breakable piece override differs from the original signed field".into()),
    }
    let wrapper = &component.entity_class_override;
    match original.field("entityClassOverride") {
        None if wrapper.state() == SourceValueState::Absent => Ok(()),
        Some(Original::Null) if wrapper.state() == SourceValueState::Null => Ok(()),
        Some(Original::Struct(class)) => check_link(
            class.field("entityClass"),
            &required(wrapper, encrypted)?.entity_class,
            encrypted,
        ),
        _ => Err("breakable replacement wrapper differs from the original".into()),
    }
}

fn check_link(
    raw: Option<&Original<'_>>,
    field: &SourcedValue<CatalogRecordReference>,
    encrypted: bool,
) -> TestResult {
    match raw {
        None if field.state() == SourceValueState::Absent => Ok(()),
        Some(Original::Null) if field.state() == SourceValueState::Null => Ok(()),
        Some(Original::Reference(target)) if target.location().is_none() => {
            let link = required(field, encrypted)?;
            if !matches!(link.status(), DefinitionStatus::Present)
                || *required(&link.guid(), encrypted)? != target.guid()
                || *required(link.target_record_index(), encrypted)? != target.record_index()
                || required(link.record_path(), encrypted)? != target.record_path()
                || required(link.target_type(), encrypted)? != target.type_name()
            {
                return Err(
                    "the replacement link differs from the original physical target".into(),
                );
            }
            Ok(())
        }
        Some(Original::Error(error)) => {
            let link = required(field, encrypted)?;
            let ((ValueError::DanglingReference { guid }, DefinitionStatus::Dangling)
            | (
                ValueError::UnexpectedReferenceType { guid, .. },
                DefinitionStatus::UnexpectedTargetType,
            )) = (error, link.status())
            else {
                return Err("unexpected replacement reference state".into());
            };
            if required(&link.guid(), encrypted)? != guid
                || link.target_record_index().value().is_some()
                || link.record_path().value().is_some()
                || link.target_type().value().is_some()
            {
                return Err("an unresolved replacement must retain only its authored GUID".into());
            }
            Ok(())
        }
        _ => Err("unexpected replacement class field".into()),
    }
}

#[derive(Default)]
struct Anchors {
    glacosite: bool,
    feynmaline: bool,
}

impl Anchors {
    fn observe(&mut self, owner: &str, component: &MineableBreakable) {
        let Some(class) = component.entity_class_override.value() else {
            return;
        };
        let Some(target) = class
            .entity_class
            .value()
            .and_then(|link| link.record_path().value())
        else {
            return;
        };
        if !owner
            .replace('\\', "/")
            .to_ascii_lowercase()
            .contains("/entities/mineable/mineablerock_groundvehicle_")
        {
            return;
        }
        let target = target.replace('\\', "/").to_ascii_lowercase();
        self.glacosite |= target
            .ends_with("/entities/scitem/carryables/1h/harvestable_mineral_1h_glacosite")
            && component.num_pieces_override.value() == Some(&25);
        self.feynmaline |= target
            .ends_with("/entities/scitem/carryables/1h/harvestable_mineral_1h_feynmaline")
            && component.num_pieces_override.value() == Some(&20);
    }
}
