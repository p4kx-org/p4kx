// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;
use std::env;

use p4kx_export::catalog_queries::contract_locations::{
    ContractLocationBatch, ContractLocationSnapshot, ContractLocationVisitSummary,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, DatasetAvailability,
};
use p4kx_export::{Kind, is_kind_leftover};
use p4kx_extraction::{Archive, Build, DataForge, DataForgeEntry};
use serde_json::{Value, json};

use super::{Check, Content, Counts, OrderedRows, Sequence, TestResult, WireDigest};
use crate::real_archive_marker_sequence;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification::print_line;

#[test]
#[ignore = "fresh process: configure the installed Build and P4KX_CONTRACT_LOCATION_MARKER_EXPECTED"]
fn installed_contract_location_visit_matches_verified_markers() -> TestResult {
    let expected: Value =
        serde_json::from_str(&env::var("P4KX_CONTRACT_LOCATION_MARKER_EXPECTED")?)?;
    equipment_input::with_archive(|archive| {
        assert_eq!(
            replay(archive)?,
            expected,
            "batched physical owners and occurrences must match the direct proof"
        );
        Ok(())
    })?;
    print_line(&format!("contractLocationVisitVerified={expected}"));
    Ok(())
}

struct Domain {
    kind: Kind,
    counts: Counts,
    owners: Vec<WireDigest>,
}

impl Domain {
    fn read(forge: &DataForge<'_>, kind: Kind) -> TestResult<Self> {
        let name = kind.rule().ok_or("mission family")?.type_name;
        let counts = super::count_declarations(forge, name)?;
        Ok(Self {
            kind,
            counts,
            owners: Vec::new(),
        })
    }
}

struct Replay {
    domains: [Domain; 3],
    canonical: Content,
    leftovers: Content,
    demand: BTreeSet<u32>,
    previous: Option<u32>,
    rows: usize,
}

impl Replay {
    fn observe(
        &mut self,
        forge: &DataForge<'_>,
        build: &Build,
        row: &ContractLocationSnapshot<'_>,
    ) -> TestResult {
        if self.previous.is_some_and(|index| index >= row.record_index) {
            return Err("visit repeated or reordered a physical owner".into());
        }
        self.previous = Some(row.record_index);
        let record = forge
            .record(row.record_index)
            .ok_or("missing physical owner")?;
        let name = record.type_name()?;
        let path = record.record_path()?;
        let domain = self
            .domains
            .iter_mut()
            .find(|domain| {
                domain
                    .kind
                    .rule()
                    .is_some_and(|rule| rule.type_name == name && rule.matches_path(path))
            })
            .ok_or("unexpected mission owner")?;
        super::verify_owner(row, &record, domain.kind, build, Check::Markers, None)?;
        let pool = if domain.kind != Kind::Contracts
            && is_kind_leftover(domain.kind, path, record.name()?)
        {
            domain.counts.leftovers += 1;
            &mut self.leftovers
        } else {
            &mut self.canonical
        };
        domain.owners.push(super::observe(
            row,
            pool,
            &mut domain.counts,
            &mut self.demand,
        )?);
        self.rows += row.rows.len();
        Ok(())
    }
}

fn replay(archive: &Archive) -> TestResult<Value> {
    let build = archive.build().ok_or("expected installed Build")?;
    let entry = DataForgeEntry::read(archive)?;
    let forge = entry.open()?;
    let session = CatalogQuerySession::from_entry(
        archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let mut replay = Replay {
        domains: [
            Domain::read(&forge, Kind::Contracts)?,
            Domain::read(&forge, Kind::ContractTemplates)?,
            Domain::read(&forge, Kind::MissionBrokerEntries)?,
        ],
        canonical: Content::default(),
        leftovers: Content::default(),
        demand: BTreeSet::new(),
        previous: None,
        rows: 0,
    };
    let summary = session.parsed(None)?.visit_contract_location_queries(
        ContractLocationBatch::All,
        None,
        |row| replay.observe(&forge, build, row),
    )?;
    finish(replay, build, &summary)
}

fn finish(
    replay: Replay,
    build: &Build,
    summary: &ContractLocationVisitSummary,
) -> TestResult<Value> {
    let mut domains = serde_json::Map::new();
    let mut owners = OrderedRows::in_wire_order();
    let mut total = 0;
    let mut occurrences = 0;
    let mut declared = false;
    // The sealed direct proof groups physical indices by mission family.
    for domain in replay.domains {
        let name = domain.kind.rule().ok_or("mission family")?.type_name;
        total += domain.counts.owners;
        occurrences += domain.counts.occurrences;
        declared |= domain.counts.declared;
        domains.insert(name.to_owned(), serde_json::to_value(domain.counts)?);
        for digest in domain.owners {
            owners.append_row(digest)?;
        }
    }
    if summary.build.as_ref() != Some(build)
        || !matches!(
            (declared, summary.availability),
            (true, DatasetAvailability::Available) | (false, DatasetAvailability::Absent)
        )
        || summary.owner_count != total
        || summary.row_count != replay.rows
        || summary.occurrence_count != occurrences
        || summary.tag_demand_count != replay.demand.len()
    {
        return Err("visitor summary differs from the observed physical owners".into());
    }
    super::report_demand(&replay.demand)?;
    Ok(json!({
        "dataset": "contractLocationQueries",
        "build": real_archive_marker_sequence::identity(build),
        "domains": domains,
        "owners": Sequence::read(&owners, total)?,
        "publishedRows": replay.canonical.digest(false)?.count,
    }))
}
