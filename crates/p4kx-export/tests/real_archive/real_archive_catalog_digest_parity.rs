// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::borrow::Borrow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::Hash;

use p4kx_extraction::{PhysicalSourceRef, SourceInventory, SourceUseRole};
use serde_json::Value;
use sha2::{Digest as _, Sha256};

use super::{TestResult, update_json_digest, wire_row};

#[path = "real_archive_slot_marker_digests.rs"]
mod slot_digests;

pub(crate) type WireDigest = [u8; 32];
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct PhysicalSlot {
    pub(crate) record_index: u32,
    pub(crate) component_ordinal: u32,
}

pub(crate) fn fingerprint(mut value: Value) -> serde_json::Result<WireDigest> {
    value.sort_all_objects();
    let mut digest = Sha256::new();
    update_json_digest(&mut digest, &value)?;
    Ok(digest.finalize().into())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ownership {
    Direct,
    Dependency,
}

#[derive(Default)]
pub(crate) struct DigestedTable {
    rows: BTreeMap<PhysicalSlot, (Ownership, WireDigest)>,
    direct_rows: usize,
}

impl DigestedTable {
    pub(crate) const fn dependency_count(&self) -> usize {
        self.rows.len() - self.direct_rows
    }
}

pub(super) fn capture_inventory<Id: Borrow<str> + Eq + Hash>(
    inventory: &SourceInventory,
    mut references: HashSet<Id>,
    mut retain_use: impl FnMut(String, Value) -> TestResult,
    retain_source: impl FnMut(String, Value) -> TestResult,
) -> TestResult {
    if references.is_empty() {
        return Err("expected original cell provenance".into());
    }
    let mut pending = BTreeSet::new();
    inventory.visit_uses(|used| -> TestResult {
        let id = used.id().as_str();
        if !references.remove(id) {
            return Ok(());
        }
        if !matches!(
            used.role(),
            SourceUseRole::Payload | SourceUseRole::Selector | SourceUseRole::Conversion
        ) {
            return Err("a value refers to a noncontributing observation".into());
        }
        retain_use(id.to_owned(), serde_json::to_value(used)?)?;
        if !pending.contains(used.source()) {
            pending.insert(used.source().clone());
        }
        Ok(())
    })?;
    if !references.is_empty() {
        return Err("a value lacks its referenced SDK source use".into());
    }

    let pending = pending.iter().map(PhysicalSourceRef::as_str).collect();
    capture_physical_sources(inventory, pending, retain_source)
}

pub(super) fn capture_physical_sources<'inventory>(
    inventory: &'inventory SourceInventory,
    mut pending: Vec<&'inventory str>,
    mut retain_source: impl FnMut(String, Value) -> TestResult,
) -> TestResult {
    let sources: HashMap<_, _> = inventory
        .iter_sources()
        .map(|source| (source.id().as_str(), source))
        .collect();
    let mut visited = HashSet::new();
    while let Some(id) = pending.pop() {
        if !visited.insert(id) {
            continue;
        }
        let source = sources
            .get(id)
            .ok_or("missing SDK physical source or ancestor")?;
        pending.extend(source.ancestors().iter().map(PhysicalSourceRef::as_str));
        retain_source(id.to_owned(), serde_json::to_value(source)?)?;
    }
    Ok(())
}
