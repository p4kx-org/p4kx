// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::btree_map::Entry;

use serde::Serialize;

use super::{
    DigestedTable, Ownership, PhysicalSlot, TestResult, WireDigest, fingerprint, wire_row,
};

impl DigestedTable {
    pub(super) fn insert_direct(&mut self, slot: PhysicalSlot, digest: WireDigest) -> TestResult {
        if self
            .rows
            .last_key_value()
            .is_some_and(|(last, _)| *last >= slot)
        {
            return Err(format!(
                "the direct SDK physical slots are unordered or duplicated at {slot:?}"
            )
            .into());
        }
        self.rows.insert(slot, (Ownership::Direct, digest));
        self.direct_rows += 1;
        Ok(())
    }

    pub(super) fn insert_dependency(
        &mut self,
        slot: PhysicalSlot,
        digest: WireDigest,
    ) -> TestResult {
        match self.rows.entry(slot) {
            Entry::Vacant(entry) => {
                entry.insert((Ownership::Dependency, digest));
                Ok(())
            }
            Entry::Occupied(entry) if entry.get() == &(Ownership::Dependency, digest) => Ok(()),
            Entry::Occupied(_) => Err(format!(
                "a linked dependency conflicts with another physical row at {slot:?}"
            )
            .into()),
        }
    }

    pub(crate) fn retain_direct_marker(
        &mut self,
        slot: PhysicalSlot,
        row: &impl Serialize,
    ) -> TestResult {
        self.insert_direct(slot, fingerprint(wire_row(row)?)?)
    }

    pub(crate) fn retain_linked_marker(
        &mut self,
        slot: PhysicalSlot,
        row: &impl Serialize,
    ) -> TestResult {
        self.insert_dependency(slot, fingerprint(wire_row(row)?)?)
    }

    pub(crate) fn physical_order_digests(&self) -> impl ExactSizeIterator<Item = WireDigest> + '_ {
        self.rows.values().map(|(_, digest)| *digest)
    }
}
