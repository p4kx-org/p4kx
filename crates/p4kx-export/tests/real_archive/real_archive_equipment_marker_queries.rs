// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::slice;

use p4kx_export::catalog_queries::equipment::{
    AmmoDefinition, AmmoSelection, EquipmentSnapshot, EquipmentVisitSummary,
};
use p4kx_export::catalog_queries::{
    CatalogRecordCoverage, CatalogRecordSelection, DatasetAvailability, ParsedCatalogQueries,
};
use p4kx_extraction::SourceValueState;

use super::rows::{Definitions, Output};
use super::{ANIMATIONS, COMBAT, EMITTERS, MAGAZINES, RECOIL, SELECTIONS, TestResult};
use crate::real_archive_catalog_table_parity as parity;

fn coverage(value: &CatalogRecordCoverage) -> TestResult {
    if !value.unreadable_headers.is_empty()
        || !value.unreadable_bodies.is_empty()
        || !value.incomplete_fields.is_empty()
    {
        return Err(format!(
            "incomplete SDK coverage: headers={}, bodies={}, fields={}",
            value.unreadable_headers.len(),
            value.unreadable_bodies.len(),
            value.incomplete_fields.len()
        )
        .into());
    }
    Ok(())
}

fn snapshot<Row>(value: &EquipmentSnapshot<'_, Row>) -> TestResult {
    if value.build().is_none() || !value.requested_languages().is_empty() {
        return Err("unexpected SDK selection".into());
    }
    parity::require_marker_inventory(value.source_inventory())?;
    coverage(value.coverage())
}

fn available(value: DatasetAvailability) -> TestResult {
    if !matches!(value, DatasetAvailability::Available) {
        return Err("SDK dataset unavailable".into());
    }
    Ok(())
}

fn visited(summary: &EquipmentVisitSummary, output: &mut Output) -> TestResult {
    available(summary.availability())?;
    coverage(summary.coverage())?;
    if !summary.missing_record_indices().is_empty() || summary.owner_count() == 0 {
        return Err("incomplete owner visit".into());
    }
    output.counts.insert("owners", summary.owner_count());
    output.counts.insert("ownerRows", summary.row_count());
    output
        .counts
        .insert("skipped", summary.coverage().skipped_leftovers);
    Ok(())
}

fn definition(rows: &mut Definitions, value: &AmmoDefinition<'_>, direct: bool) -> TestResult {
    let index = *value
        .source()
        .record_index()
        .value()
        .ok_or("missing physical definition index")?;
    let guid = value
        .source()
        .guid()
        .value()
        .ok_or("missing physical definition GUID")?
        .to_string();
    let dependency = match value.selection() {
        AmmoSelection::Dependency => true,
        AmmoSelection::Selected => false,
        _ => return Err("unknown definition selection".into()),
    };
    rows.retain(
        index,
        guid,
        parity::fingerprint(parity::wire_row(value)?)?,
        direct,
        dependency,
    )
}

pub(super) fn projectiles(parsed: &ParsedCatalogQueries<'_>, output: &mut Output) -> TestResult {
    let mut definitions = Definitions::default();
    parsed.with_ammo_definitions(
        CatalogRecordSelection::All,
        None,
        |selected| -> TestResult {
            snapshot(&selected)?;
            available(selected.availability())?;
            output
                .counts
                .insert("skippedDefinitions", selected.coverage().skipped_leftovers);
            for row in selected.rows() {
                definition(&mut definitions, row, true)?;
            }
            Ok(())
        },
    )??;
    let summary = parsed.visit_projectile_ammo(
        CatalogRecordSelection::All,
        None,
        |_, batch| -> TestResult {
            snapshot(batch)?;
            for owner in batch.rows() {
                coverage(&owner.dependency_coverage)?;
                output.append(SELECTIONS, &owner.selections)?;
                output.append(EMITTERS, &owner.countermeasure_emitters)?;
                for row in &owner.ammo_definitions {
                    definition(&mut definitions, row, false)?;
                }
            }
            Ok(())
        },
    )?;
    visited(&summary, output)?;
    definitions.append(output)
}

pub(super) fn combat(parsed: &ParsedCatalogQueries<'_>, output: &mut Output) -> TestResult {
    let summary = parsed.visit_weapon_combat_bases(
        CatalogRecordSelection::All,
        None,
        |_, batch| -> TestResult {
            snapshot(batch)?;
            for owner in batch.rows() {
                coverage(&owner.projectile_ammo.dependency_coverage)?;
                output.append(COMBAT, &owner.combat_bases)?;
            }
            Ok(())
        },
    )?;
    visited(&summary, output)
}

pub(super) fn magazines(parsed: &ParsedCatalogQueries<'_>, output: &mut Output) -> TestResult {
    let summary = parsed.visit_weapon_magazine_resolutions(
        CatalogRecordSelection::All,
        None,
        |_, batch| -> TestResult {
            snapshot(batch)?;
            output.append(MAGAZINES, batch.rows())
        },
    )?;
    visited(&summary, output)
}

pub(super) fn recoil(parsed: &ParsedCatalogQueries<'_>, output: &mut Output) -> TestResult {
    parsed.with_weapon_recoil_definitions(CatalogRecordSelection::All, None, |selected| {
        snapshot(&selected)?;
        available(selected.availability())?;
        output
            .counts
            .insert("skipped", selected.coverage().skipped_leftovers);
        output.append(RECOIL, selected.rows())
    })?
}

pub(super) fn animations(parsed: &ParsedCatalogQueries<'_>, output: &mut Output) -> TestResult {
    let summary =
        parsed.visit_weapon_animation_candidates(CatalogRecordSelection::All, None, |row| {
            output.append(ANIMATIONS, slice::from_ref(row))
        })?;
    available(summary.availability)?;
    coverage(&summary.coverage)?;
    parity::require_marker_inventory(&summary.source_inventory)?;
    if summary.build.is_none()
        || summary.graph_coverage.player_state != Some(SourceValueState::Present)
        || !summary.dependency_coverage.is_complete()
    {
        return Err("incomplete animation inputs".into());
    }
    output
        .counts
        .insert("skipped", summary.coverage.skipped_leftovers);
    output.counts.insert("visited", summary.row_count);
    output
        .counts
        .insert("players", summary.graph_coverage.player_candidates);
    output.counts.insert(
        "unresolvedControllers",
        summary.graph_coverage.unresolved_controllers,
    );
    output.counts.insert(
        "unresolvedDatabases",
        summary.graph_coverage.unresolved_databases,
    );
    output.counts.insert(
        "unresolvedBranches",
        summary.graph_coverage.unresolved_branches,
    );
    output
        .counts
        .insert("cyclicBranches", summary.graph_coverage.cyclic_branches);
    output.counts.insert(
        "incompletePlayerComponents",
        summary.graph_coverage.incomplete_player_components,
    );
    output
        .counts
        .insert("incompleteScopes", summary.graph_coverage.incomplete_scopes);
    Ok(())
}
