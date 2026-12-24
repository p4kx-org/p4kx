// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_extraction::{
    CancelToken, DataForgeError, EvidenceMode, Guid, Record, RecordTree, TreeBuilder,
};

use super::{Evidence, dependency_source, manifest_guid, tag_guids};
use crate::CatalogError;
use crate::build::original_input::OriginalCatalogInput;
use crate::catalog_query_session::checkpoint;
use crate::export_ledger::ExportLedger;

/// Retains the physical manifest and tag decisions reached by successive Ship groups.
pub(crate) struct ShipDependencies<'read, 'source> {
    input: &'read OriginalCatalogInput<'read, 'source>,
    resolved: HashSet<Guid>,
    evidence: Evidence,
}

impl<'read, 'source> ShipDependencies<'read, 'source> {
    pub(crate) fn new(input: &'read OriginalCatalogInput<'read, 'source>) -> Self {
        Self {
            input,
            resolved: HashSet::new(),
            evidence: Evidence::default(),
        }
    }

    pub(crate) const fn evidence(&self) -> &Evidence {
        &self.evidence
    }

    /// Reads each newly reached GUID's entire physical alias set.
    pub(crate) fn prepare<'tree>(
        &mut self,
        ships: impl IntoIterator<Item = &'tree RecordTree<'source>>,
        cancel: Option<&CancelToken>,
    ) -> Result<ExportLedger, CatalogError>
    where
        'source: 'tree,
    {
        let mut targets = ship_targets(ships, cancel)?;
        targets.retain(|guid| !self.resolved.contains(guid));
        let (evidence, ledger) = read_targets(self.input, &targets, cancel)?;
        self.resolved.extend(targets);
        self.evidence.crewed.extend(evidence.crewed);
        self.evidence.unmanned.extend(evidence.unmanned);
        self.evidence.unreadable.extend(evidence.unreadable);
        self.evidence.proofs.extend(evidence.proofs);
        self.evidence.invalid_alias |= evidence.invalid_alias;
        Ok(ledger)
    }
}

impl Evidence {
    pub(crate) fn rank_readable(&self) -> bool {
        !self.invalid_alias && self.unreadable.is_empty()
    }

    pub(super) fn read_values(
        records: &[Record<'_>],
        cancel: Option<&CancelToken>,
    ) -> Result<Self, CatalogError> {
        let mut trees = TreeBuilder::new();
        let mut evidence = Self::default();
        for record in records {
            checkpoint(cancel)?;
            let Ok(name) = record.type_name() else {
                evidence.invalid_alias = true;
                continue;
            };
            if super::evidence_type(name) {
                match trees.build(record) {
                    Ok(tree) => {
                        evidence.invalid_alias |= !dependency_source::readable(&tree);
                        evidence.include(super::project_evidence(&tree));
                    }
                    Err(DataForgeError::ObservationStopped) => return Err(CatalogError::Cancelled),
                    Err(_) => {
                        evidence.unreadable.insert(record.guid());
                    }
                }
            }
        }
        Ok(evidence)
    }

    /// Reads the physical manifest and tag aliases reached by the selected Ships.
    pub(crate) fn read_for_ships<'tree, 'source: 'tree>(
        ships: impl IntoIterator<Item = &'tree RecordTree<'source>>,
        input: &OriginalCatalogInput<'_, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<(Self, ExportLedger), CatalogError> {
        let targets = ship_targets(ships, cancel)?;
        read_targets(input, &targets, cancel)
    }
}

fn ship_targets<'tree, 'source: 'tree>(
    ships: impl IntoIterator<Item = &'tree RecordTree<'source>>,
    cancel: Option<&CancelToken>,
) -> Result<HashSet<Guid>, CatalogError> {
    let mut targets = HashSet::new();
    for tree in ships {
        checkpoint(cancel)?;
        targets.extend(manifest_guid(tree));
        targets.extend(tag_guids(tree));
    }
    Ok(targets)
}

fn read_targets(
    input: &OriginalCatalogInput<'_, '_>,
    targets: &HashSet<Guid>,
    cancel: Option<&CancelToken>,
) -> Result<(Evidence, ExportLedger), CatalogError> {
    let mut records = Vec::new();
    for guid in targets {
        checkpoint(cancel)?;
        records.extend(input.forge().records_by_guid(*guid));
    }
    records.sort_by_key(Record::index);
    if input.origins().uses.evidence_mode() == EvidenceMode::ValuesOnly {
        let evidence = Evidence::read_values(&records, cancel)?;
        return Ok((evidence, ExportLedger::default()));
    }
    let (evidence, _, ledger) = Evidence::read_captured(&records, input, cancel)?;
    Ok((evidence, ledger))
}
