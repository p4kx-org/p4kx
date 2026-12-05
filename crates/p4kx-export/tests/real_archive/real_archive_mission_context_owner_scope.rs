// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet, HashSet};

use p4kx_export::catalog_queries::CanonicalRecordHeader;
use p4kx_export::{Kind, is_kind_leftover};
use p4kx_extraction::{DataForge, DataForgeEntry, Guid};

use super::TestResult;

const OWNER_KINDS: [Kind; 4] = [
    Kind::Contracts,
    Kind::ContractScenarios,
    Kind::ContractTemplates,
    Kind::MissionBrokerEntries,
];

pub(in super::super) struct OwnerScopes(Vec<OwnerScope>);

impl OwnerScopes {
    pub(in super::super) fn read(input: &DataForgeEntry) -> TestResult<Self> {
        let forge = input.open()?;
        let mut scopes = Vec::new();
        for kind in OWNER_KINDS {
            scopes.push(OwnerScope::read(&forge, kind)?);
        }
        Ok(Self(scopes))
    }

    pub(in super::super) fn get(&self, kind: Kind) -> Option<&OwnerScope> {
        self.0.iter().find(|scope| scope.kind == kind)
    }
}

pub(in super::super) struct OwnerScope {
    kind: Kind,
    owners: BTreeMap<u32, Guid>,
    pub(super) skipped: usize,
}

impl OwnerScope {
    pub(super) fn read(forge: &DataForge<'_>, kind: Kind) -> TestResult<Self> {
        let rule = kind.rule().ok_or("missing original mission owner rule")?;
        if !forge
            .structs()
            .any(|structure| structure.name().is_ok_and(|name| name == rule.type_name))
        {
            return Err(format!("missing original source declaration {}", rule.type_name).into());
        }
        let mut scope = Self {
            kind,
            owners: BTreeMap::new(),
            skipped: 0,
        };
        for record in forge.records() {
            let path = record.record_path();
            if path.as_ref().is_ok_and(|path| !rule.matches_path(path)) {
                continue;
            }
            if record.type_name()? != rule.type_name {
                continue;
            }
            let path = path?;
            if kind != Kind::Contracts && is_kind_leftover(kind, path, record.name()?) {
                scope.skipped += 1;
                continue;
            }
            scope.owners.insert(record.index(), record.guid());
        }
        Ok(scope)
    }

    pub(super) fn guids(&self) -> HashSet<Guid> {
        self.owners.values().copied().collect()
    }

    pub(super) fn check_positions(&self, positions: impl Iterator<Item = u32>) -> TestResult {
        let mut observed = BTreeSet::new();
        for position in positions {
            if !self.owners.contains_key(&position) || !observed.insert(position) {
                return Err("the SDK emitted a foreign or repeated physical mission owner".into());
            }
        }
        if observed.len() != self.owners.len() {
            return Err("the SDK omitted physical owners from the original mission census".into());
        }
        Ok(())
    }

    pub(super) fn check_headers<'row, 'source: 'row>(
        &self,
        headers: impl Iterator<Item = &'row CanonicalRecordHeader<'source>>,
    ) -> TestResult {
        let mut positions = Vec::new();
        for header in headers {
            let position = header
                .record_index()
                .value()
                .copied()
                .ok_or("unreadable mission owner index")?;
            if self.owners.get(&position) != header.guid().value() {
                return Err("the SDK mission owner GUID differs from the original Record".into());
            }
            positions.push(position);
        }
        self.check_positions(positions.into_iter())
    }
}
