// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::mission_boards::{BoardDetails, BoardType};
use p4kx_export::catalog_queries::{
    BoardCandidateSnapshot, BoardSelection, CatalogLanguageSelection, CatalogQuerySession,
    CatalogRecordSelection,
};

use crate::real_archive_catalog_table_parity::TestResult;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification as report;

#[path = "../support/contract_summary_projection.rs"]
mod projection;

#[test]
#[ignore = "installed Archive: compare all compact contract fields and linked location declarations"]
fn installed_contract_summary_projection() -> TestResult {
    equipment_input::with_archive(|archive| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let parsed = session.parsed(None)?;
        let all = CatalogRecordSelection::All;
        let compact = parsed.with_contract_summaries(all, None, |snapshot| -> TestResult<_> {
            if snapshot.rows.is_empty() {
                return Err("expected contract rows".into());
            }
            for row in &snapshot.rows {
                for &guid in &row.property_set_guids {
                    snapshot.location_set(guid).ok_or("missing linked location set")?;
                }
            }
            let handler_only = snapshot.rows.iter().filter(|row|
                (row.handler_not_for_release == Some(true) || row.handler_work_in_progress == Some(true))
                && row.not_for_release != Some(true) && row.work_in_progress != Some(true)
                && row.sub_contract_guid.value().is_none()
            ).count();
            let scoped = snapshot.location_sets.iter().flat_map(|set| set.properties.iter().flatten())
                .filter(|slot| slot.scoped_location.is_some()).count();
            let count = |kind| snapshot.rows.iter().filter(|row| row.mission_board_availability == Some(kind)).count();
            let sharing = snapshot.rows.iter().flat_map(|row| &row.standing_requirements)
                .filter(|term| term.include_prerequisite_when_sharing.is_some()).count();
            let preview = snapshot.rows.iter().filter(|row| row.template_pre_show_objectives == Some(true)).count();
            let calculated = snapshot.rows.iter().filter(|row| row.has_calculated_reward_on_success == Some(true)).count();
            report::print_line(&format!(
                "Contract summaries rows={} handler_only_parents={handler_only} career={} notice={} sets={} scoped={scoped} sharing_flags={sharing} preview={preview} calculated={calculated}",
                snapshot.rows.len(),count("Career"),count("Notice"),snapshot.location_sets.len()
            ));
            projection::compact(&snapshot)
        })??;
        let detailed =
            parsed.with_contracts(all, None, |snapshot| projection::detailed(&snapshot))??;
        if compact != detailed {
            return Err(
                "compact contract fields, order or linked location declarations differ".into(),
            );
        }
        Ok(())
    })
}

#[test]
#[ignore = "installed Archive: verify board groups against every original tab and summary"]
fn installed_board_candidate_links() -> TestResult {
    equipment_input::with_archive(|archive| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::AllAvailable, None)?;
        session.with_board_candidates(CatalogRecordSelection::All, None, |snapshot| {
            check_groups(&snapshot)?;
            check_tabs(&snapshot)?;
            for row in snapshot.summaries {
                crate::real_archive_contract_gaps::check_giver(
                    &serde_json::to_value(row)?,
                    crate::catalog_v3_consumer::source_values::marker_source_value,
                )?;
            }
            report::print_line(&format!(
                "Board links boards={} groups={} summaries={} notice={} local={}",
                snapshot.boards.len(),
                snapshot.career.len(),
                snapshot.summaries.len(),
                snapshot.notice.len(),
                snapshot.local_generators.len()
            ));
            Ok::<(), Box<dyn std::error::Error>>(())
        })??;
        Ok(())
    })
}

fn check_groups(snapshot: &BoardCandidateSnapshot<'_, '_>) -> TestResult {
    let mut seen = std::collections::HashSet::new();
    for group in &snapshot.career {
        if !seen.insert(group.faction) {
            return Err("duplicate Career group".into());
        }
        let expected = snapshot
            .summaries
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                (row.mission_board_availability == Some("Career")
                    && row.faction.as_ref()?.guid == group.faction)
                    .then_some(index)
            });
        if !expected.eq(group.rows.iter().copied()) {
            return Err("Career membership or order differs".into());
        }
    }
    let mut notice = Vec::new();
    let mut unassigned = Vec::new();
    for (index, row) in snapshot.summaries.iter().enumerate() {
        if let Some(kind) = row.mission_board_availability {
            let local = snapshot
                .local_generator(row)
                .ok_or("missing handler configuration")?;
            if local
                .mission_board_availability()
                .and_then(|field| field.value())
                .copied()
                != Some(kind)
            {
                return Err("board kind differs from the original handler".into());
            }
        }
        match (row.mission_board_availability, row.faction.as_ref()) {
            (Some("Notice"), _) => notice.push(index),
            (Some("Career"), None) => unassigned.push(index),
            (Some("Career"), Some(faction)) if !seen.contains(&faction.guid) => {
                return Err("missing Career group".into());
            }
            _ => {}
        }
    }
    if snapshot.summaries.is_empty()
        || notice != snapshot.notice
        || unassigned != snapshot.unassigned_career
    {
        return Err("missing summaries or incorrect Notice or unassigned membership".into());
    }
    Ok(())
}

fn check_tabs(snapshot: &BoardCandidateSnapshot<'_, '_>) -> TestResult {
    for candidate in &snapshot.boards {
        let details = candidate.board.board_type().value().map(BoardType::details);
        match (details, candidate.selection.as_ref()) {
            (
                Some(BoardDetails::Career { factions, .. }),
                Some(BoardSelection::Career { tabs }),
            ) => {
                let slots = factions.value().ok_or("missing faction list")?;
                if tabs.len() != slots.len() {
                    return Err("tab count differs from the original slots".into());
                }
                for (slot, tab) in slots.iter().zip(tabs) {
                    let expected = slot.value().and_then(|link| link.guid().value().copied());
                    let actual = tab
                        .map(|i| {
                            snapshot
                                .career
                                .get(i)
                                .map(|group| group.faction.get())
                                .ok_or("invalid tab index")
                        })
                        .transpose()?;
                    if expected != actual {
                        return Err("tab differs from the original faction slot".into());
                    }
                }
            }
            (Some(BoardDetails::Career { factions, .. }), None) if factions.value().is_none() => {}
            (Some(BoardDetails::Notice), Some(BoardSelection::Notice))
            | (None | Some(BoardDetails::Base | BoardDetails::Authored), None) => {}
            _ => return Err("selection differs from the original board type".into()),
        }
    }
    Ok(())
}
