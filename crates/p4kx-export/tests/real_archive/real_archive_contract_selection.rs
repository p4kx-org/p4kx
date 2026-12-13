// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::env;

use p4kx_export::catalog_queries::{
    CatalogGuid, CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection,
    ContractEntry, ContractKey, ContractSnapshot, DatasetAvailability,
};
use p4kx_extraction::{Archive, Build};
use sha2::{Digest as _, Sha256};

use super::pools::Pools;
use super::{OwnerScope, Proof, ScopedTextProof, TestResult, TextRows};
use crate::real_archive_catalog_table_parity as parity;
use crate::real_archive_catalog_table_parity::digest_parity::WireDigest;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification;

const SELECTOR: &str = "P4KX_CONTRACT_PROJECTION_SELECTION";

#[test]
#[ignore = "same Build: configure a contract selection and the sealed Normal Full producer"]
fn installed_selected_contract_matches_complete_catalog() -> TestResult {
    super::compare(Some(Selection::configured()?))
}

#[test]
#[ignore = "installed Archive: measure one configured contract selection in a fresh process"]
fn installed_selected_contract_cold_query() -> TestResult {
    let selection = Selection::configured()?;
    equipment_input::with_archive(|archive| {
        let evidence = selection.read(archive)?;
        real_archive_verification::print_line(&evidence.receipt());
        Ok(())
    })
}

#[derive(Clone, Copy)]
pub(super) enum Selection {
    Record(u32),
    Key(ContractKey),
}

impl Selection {
    fn configured() -> TestResult<Self> {
        Self::parse(&env::var(SELECTOR)?)
    }

    pub(super) fn parse(value: &str) -> TestResult<Self> {
        if let Some(index) = value.strip_prefix("record/") {
            return Ok(Self::Record(index.parse()?));
        }
        if let Some(key) = value.strip_prefix("key/") {
            let (parent, child) = key
                .split_once('/')
                .map_or((key, None), |(parent, child)| (parent, Some(child)));
            return Ok(Self::Key(ContractKey::new(
                parent.parse()?,
                child.map(str::parse).transpose()?,
            )));
        }
        Err(format!("{SELECTOR} requires record/<index> or key/<guid>[/<sub-guid>]").into())
    }

    const fn kind(self) -> &'static str {
        match self {
            Self::Record(_) => "record",
            Self::Key(key) if key.sub_contract_guid().is_some() => "child",
            Self::Key(_) => "parent",
        }
    }

    fn matches(self, row: &ContractEntry<'_>) -> bool {
        match self {
            Self::Record(index) => row.base.source.record_index() == index,
            Self::Key(key) => {
                row.base.guid.value().copied().map(CatalogGuid::get) == Some(key.contract_guid())
                    && row
                        .base
                        .sub_contract_guid
                        .value()
                        .copied()
                        .map(CatalogGuid::get)
                        == key.sub_contract_guid()
            }
        }
    }

    pub(super) fn read(self, archive: &Archive) -> TestResult<Evidence> {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::AllAvailable, None)?;
        let parsed = session.parsed(None)?;
        let inspect = |snapshot: ContractSnapshot<'_>| {
            if snapshot.build.as_ref() != archive.build() {
                return Err("the selected contract query identifies a different Build".into());
            }
            self.observe(&snapshot)
        };
        match self {
            Self::Record(index) => {
                parsed.with_contracts(CatalogRecordSelection::RecordIndex(index), None, inspect)?
            }
            Self::Key(key) => parsed.with_contract(key, None, inspect)?,
        }
    }

    pub(super) fn observe(self, snapshot: &ContractSnapshot<'_>) -> TestResult<Evidence> {
        parity::require_marker_inventory(&snapshot.source_inventory)?;
        let coverage = &snapshot.coverage;
        if !matches!(snapshot.availability, DatasetAvailability::Available)
            || snapshot.rows.is_empty()
            || (matches!(self, Self::Key(_)) && snapshot.rows.len() != 1)
            || snapshot.rows.iter().any(|row| !self.matches(row))
            || !coverage.selected.unreadable_headers.is_empty()
            || !coverage.selected.unreadable_bodies.is_empty()
            || !coverage.dependencies.unreadable_headers.is_empty()
            || !coverage.dependencies.survey_failures.is_empty()
            || !coverage.dependencies.forward_failures.is_empty()
            || !coverage.projection_failures.is_empty()
        {
            return Err(
                "expected readable, nonempty contracts in exactly the requested scope".into(),
            );
        }
        let rows = self.pairs(snapshot)?;
        check_links(snapshot)?;
        TextRows::select(&snapshot.game_texts, super::text_keys(snapshot))?;
        let mut texts = ScopedTextProof::default();
        texts.retain_markers(&snapshot.public_names, &snapshot.game_texts)?;
        let mut pools = Pools::default();
        pools.merge(
            &snapshot.entity_spawns,
            &snapshot.npc_spawns,
            &snapshot.ship_spawns,
            &snapshot.location_queries,
            &snapshot.game_texts,
            &mut texts,
        )?;
        let mut digest = Sha256::new();
        parity::update_json_digest(
            &mut digest,
            &(
                snapshot.build.as_ref().map(Build::change_number),
                self.kind(),
                &rows,
                &snapshot.entity_spawns,
                &snapshot.npc_spawns,
                &snapshot.ship_spawns,
                &snapshot.location_queries,
                &snapshot.public_names,
                &snapshot.game_texts,
            ),
        )?;
        Ok(Evidence {
            selection: self,
            rows,
            pools,
            texts,
            digest: parity::hex_digest(digest.finalize().into())?,
        })
    }

    fn pairs(self, snapshot: &ContractSnapshot<'_>) -> TestResult<Vec<WireDigest>> {
        if snapshot.rows.len() != snapshot.mission_titles.len() {
            return Err("the contract and title counts differ".into());
        }
        snapshot
            .rows
            .iter()
            .zip(&snapshot.mission_titles)
            .filter(|(row, _)| self.matches(row))
            .map(|pair| Ok(parity::fingerprint(parity::wire_row(&pair)?)?))
            .collect()
    }
}

fn check_links(snapshot: &ContractSnapshot<'_>) -> TestResult {
    let rows = snapshot.rows.iter().map(|row| &row.base);
    check_targets(
        "entity spawn pool",
        snapshot.entity_spawns.iter().map(|pool| pool.guid),
        rows.clone()
            .flat_map(|base| &base.entity_spawns)
            .map(|link| link.pool_guid),
    )?;
    check_targets(
        "NPC spawn pool",
        snapshot.npc_spawns.iter().map(|pool| pool.guid),
        rows.clone()
            .flat_map(|base| &base.npc_spawns)
            .map(|link| link.pool_guid),
    )?;
    check_targets(
        "ship spawn pool",
        snapshot.ship_spawns.iter().map(|pool| pool.guid),
        rows.clone()
            .flat_map(|base| &base.ship_spawns)
            .map(|link| link.pool_guid),
    )?;
    check_targets(
        "location query",
        snapshot.location_queries.iter().map(|query| query.guid),
        rows.clone()
            .flat_map(|base| &base.location_queries)
            .map(|link| link.query_guid),
    )?;
    check_targets(
        "property set",
        snapshot.mission_property_sets.iter().map(|set| set.guid),
        rows.flat_map(|base| &base.property_set_guids).copied(),
    )
}

fn check_targets(
    kind: &str,
    definitions: impl Iterator<Item = CatalogGuid>,
    mut links: impl Iterator<Item = CatalogGuid>,
) -> TestResult {
    let present: HashSet<_> = definitions.collect();
    if links.any(|id| !present.contains(&id)) {
        return Err(format!("a selected contract lacks a linked {kind}").into());
    }
    Ok(())
}

pub(super) struct Evidence {
    selection: Selection,
    rows: Vec<WireDigest>,
    pools: Pools,
    texts: ScopedTextProof,
    digest: String,
}

impl Evidence {
    pub(super) fn receipt(&self) -> String {
        format!(
            "contractSelection={} rows={} contractSelectionSha256={}",
            self.selection.kind(),
            self.rows.len(),
            self.digest,
        )
    }

    pub(super) fn retain(
        self,
        scope: &OwnerScope,
        snapshot: ContractSnapshot<'_>,
    ) -> TestResult<Proof> {
        // The complete query is checked against the sealed producer in the same run.
        if self.selection.pairs(&snapshot)? != self.rows {
            return Err(
                "selected contracts or titles differ from the complete ordered scope".into(),
            );
        }
        let proof = super::retain(scope, snapshot, self.texts)?;
        proof.pools.check_subset(&self.pools)?;
        Ok(proof)
    }
}
