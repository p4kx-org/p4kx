// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::sync::Arc;

use p4kx_assembly::ArchiveFiles;
use p4kx_extraction::{
    CancelToken, Record, RecordTree, SourceLocation, SourceUseRole, SourceValueState, StructValue,
};

use crate::build::original_input::{self, OriginalCatalogInput};
use crate::catalog_v3::authored_fields::ship_source_read::{self, DefinitionMembership};
use crate::digest::Digest;
use crate::entity_selection::{self, Selected};
use crate::export_diagnostic::ExportSourceRole;
use crate::guid_text::CatalogGuid;
use crate::loadout::ledger::{Capture, structure_binding};
use crate::playability_projection::OwnerProof;
use crate::playability_rules::Evidence;
use crate::record_header_field::RecordHeaderField;
use crate::record_observation::RecordObservation;
use crate::source_header;
use crate::variant_evidence::VariantEvidence;
use crate::variants::comparison::Comparison;
use crate::variants::{ShipDefinitionKey, VariantMember, VariantRank};
use crate::{CatalogError, ExportAccountingError, Kind};

pub(super) enum Candidate {
    Other,
    Unknown(Comparison),
    Admitted(Comparison),
}

pub(super) enum Membership<'source> {
    Unrelated,
    Unknown(Comparison),
    Reached {
        definition: ShipDefinitionKey,
        structural: Comparison,
        rank: Option<Ranking<'source>>,
    },
}

pub(super) struct Ranking<'source> {
    pub(super) digest: Digest,
    pub(super) rank: VariantRank<'source>,
    pub(super) evidence: Comparison,
}

pub(super) fn admission(
    input: &OriginalCatalogInput<'_, '_>,
    record: &Record<'_>,
) -> Result<Candidate, CatalogError> {
    let mut fields = Vec::new();
    let actual = entity_selection::select_family_observed(record, Kind::Ships, |field, role| {
        if input.collects_evidence() || role == SourceUseRole::Attempted {
            fields.push((field, role));
        }
    });
    #[cfg(test)]
    crate::variants::observation::header(fields.len());
    if matches!(&actual, Ok(found) if *found != Some(Selected::Entity(Kind::Ships))) {
        return Ok(Candidate::Other);
    }
    let owner = input.record_context(record)?;
    let mut uses = Vec::new();
    for (field, role) in fields {
        owner.append_header_input(field, role, &mut uses)?;
    }
    if !input.collects_evidence() {
        return Ok(if actual.is_ok() {
            Candidate::Admitted(Comparison::Readable)
        } else {
            Candidate::Unknown(Comparison::Unreadable)
        });
    }
    for field in [RecordHeaderField::RecordIndex, RecordHeaderField::Guid] {
        uses.push(owner.observe_header(field, SourceUseRole::Selector)?);
    }
    let evidence = Comparison::Checked(VariantEvidence::from_uses(
        &input.origins().uses,
        &uses,
        actual.is_ok(),
    ));
    Ok(if actual.is_ok() {
        Candidate::Admitted(evidence)
    } else {
        Candidate::Unknown(evidence)
    })
}

pub(super) fn unreadable_body(
    input: &OriginalCatalogInput<'_, '_>,
    record: &Record<'_>,
    header: &Comparison,
) -> Result<Comparison, CatalogError> {
    let attempt = input.origins().dataforge.at(
        original_input::record_body_location(record.index()),
        SourceUseRole::Attempted,
    )?;
    if !input.collects_evidence() {
        return Ok(Comparison::Unreadable);
    }
    let sources = &input.origins().uses;
    let body = VariantEvidence::from_uses(sources, &[attempt], false);
    VariantEvidence::join(sources, [header.checked()?, &body], false).map(Comparison::Checked)
}

pub(super) fn definition_census(
    input: &OriginalCatalogInput<'_, '_>,
    inspected: usize,
) -> Result<Comparison, CatalogError> {
    if inspected != input.forge().record_count() {
        return Err(ExportAccountingError::MissingFieldInspection.into());
    }
    if !input.collects_evidence() {
        return Ok(Comparison::Readable);
    }
    let end = u64::try_from(inspected).map_err(|_| ExportAccountingError::CounterOverflow)?;
    let sources = &input.origins().uses;
    let census = input.origins().dataforge.at(
        SourceLocation::Subresource {
            namespace: "dataforgeShipVehicleDefinitionSurvey".to_owned(),
            indices: vec![0, end],
            field: "Components.VehicleComponentParams.vehicleDefinition".to_owned(),
        },
        SourceUseRole::Selector,
    )?;
    let origin = sources.origin_with_origins(
        [
            &original_input::record_inventory(input)?,
            &sources.origin(&[census], true),
        ],
        true,
    )?;
    Ok(Comparison::Checked(VariantEvidence::from_origin(origin)))
}

pub(super) fn read<'source>(
    input: &'source OriginalCatalogInput<'source, 'source>,
    files: &ArchiveFiles<'source>,
    record: &Record<'source>,
    tree: &RecordTree<'source>,
    wanted: &HashSet<ShipDefinitionKey>,
    cancel: Option<&CancelToken>,
) -> Result<Membership<'source>, CatalogError> {
    let owner = RecordObservation::project(input, record)?;
    let operands = ship_source_read::read_variant_operands(tree, input, &owner, cancel)?;
    let membership = if operands.definition_prefix_complete {
        DefinitionMembership::of(&operands.definition)
    } else {
        DefinitionMembership::Unavailable
    };
    let definition = match membership {
        DefinitionMembership::Comparable(key) if wanted.contains(&key) => key,
        DefinitionMembership::Unavailable => {
            return Ok(Membership::Unknown(Comparison::from_field(
                &input.origins().uses,
                operands.definition.origin(),
                false,
            )?));
        }
        DefinitionMembership::Comparable(_) | DefinitionMembership::Excluded => {
            return Ok(Membership::Unrelated);
        }
    };
    let configured = operands.definition.map_ref(|path| !path.trim().is_empty());
    let (decision, structural) = structure(
        input,
        files,
        &owner,
        tree,
        structure_binding::Operands {
            record_index: record.index(),
            vehicle: &configured,
            modification: &operands.modification,
        },
        cancel,
    )?;
    let rank = if let structure_binding::Decision::Digest(digest) = decision {
        Some(rank_candidate(
            input,
            tree,
            operands.vehicle,
            &operands.playability,
            digest,
            cancel,
        )?)
    } else {
        None
    };
    Ok(Membership::Reached {
        definition,
        structural,
        rank,
    })
}

fn structure<'source>(
    input: &'source OriginalCatalogInput<'source, 'source>,
    files: &ArchiveFiles<'source>,
    owner: &RecordObservation<'_, 'source>,
    tree: &RecordTree<'source>,
    operands: structure_binding::Operands<'_>,
    cancel: Option<&CancelToken>,
) -> Result<(structure_binding::Decision, Comparison), CatalogError> {
    let record = owner.record();
    if !input.collects_evidence() {
        let decision =
            structure_binding::read_value(input.forge(), files, record, tree, operands, cancel)?;
        let readable = decision != structure_binding::Decision::Unavailable;
        return Ok((decision, Comparison::from_readable(readable)));
    }
    let ledger = crate::export_field_walk::inspect_observed(
        Some(input),
        tree,
        owner,
        Some(Kind::Loadouts),
        ExportSourceRole::Dependency,
        cancel,
    )?;
    let capture = Arc::new(Capture::for_input(input, &ledger, cancel, Kind::Loadouts));
    let observed = structure_binding::read(&capture, files, record, tree, operands)?;
    Ok((observed.decision, Comparison::Checked(observed.evidence)))
}

fn rank_candidate<'source>(
    input: &OriginalCatalogInput<'_, '_>,
    tree: &RecordTree<'source>,
    vehicle: Option<&StructValue<'source>>,
    owner: &OwnerProof,
    digest: Digest,
    cancel: Option<&CancelToken>,
) -> Result<Ranking<'source>, CatalogError> {
    let (evidence, _) = Evidence::read_for_ships([tree], input, cancel)?;
    let playability = owner.decide(tree, vehicle, &evidence, input)?;
    let complete = matches!(
        playability.state(),
        SourceValueState::Present | SourceValueState::Absent
    );
    let (class_name, evidence) = if input.collects_evidence() {
        let class = source_header::class_name(tree, input.origins())?;
        let name = class
            .value()
            .copied()
            .ok_or(ExportAccountingError::MissingFieldInspection)?;
        let origin = input
            .origins()
            .uses
            .origin_with_origins([class.origin(), playability.origin()], complete)?;
        (
            name,
            Comparison::Checked(VariantEvidence::from_origin(origin)),
        )
    } else {
        (
            crate::record_fields::class_name(tree),
            Comparison::from_readable(complete),
        )
    };
    Ok(Ranking {
        digest,
        rank: VariantRank {
            member: VariantMember {
                guid: CatalogGuid(tree.guid()),
                record_index: tree.record_index(),
            },
            class_name,
            playability: playability.value().copied(),
        },
        evidence,
    })
}
