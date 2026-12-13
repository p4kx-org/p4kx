// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{
    DataForgeOrigin, EntryOrigin, InputScope, PhysicalSource, PhysicalSourceRef, SourceInput,
    SourceInventory, SourceUses,
};

use super::{TestResult, physical_facts};

pub(in super::super) struct Proof {
    pub(super) inventory: SourceInventory,
    leaf: PhysicalSourceRef,
}

impl Proof {
    pub(in super::super) fn read(origin: &DataForgeOrigin) -> TestResult<Self> {
        Self::read_with_payload(origin, None)
    }

    pub(in super::super) fn read_with_payload<'entry>(
        origin: &DataForgeOrigin,
        additional: impl IntoIterator<Item = &'entry EntryOrigin>,
    ) -> TestResult<Self> {
        let DataForgeOrigin::Archive(origin) = origin else {
            return Err("expected original Archive-bound DataForge evidence".into());
        };
        let uses = SourceUses::new();
        let scope = uses
            .observe(SourceInput::Archive(origin), InputScope::Payload)
            .map_err(|_| "original DataForge evidence capture failed")?;
        for entry in additional {
            uses.observe(SourceInput::Archive(entry), InputScope::Payload)
                .map_err(|_| "original additional payload evidence capture failed")?;
        }
        Ok(Self {
            leaf: scope.source_ref().clone(),
            inventory: uses
                .freeze()
                .map_err(|_| "original evidence freeze failed")?,
        })
    }

    pub(in super::super) fn mapped_leaf<'actual>(
        &self,
        inventory: &'actual SourceInventory,
    ) -> TestResult<&'actual PhysicalSource> {
        let mut mapping = BTreeMap::new();
        for expected in self.inventory.iter_sources() {
            let mut matches = inventory
                .iter_sources()
                .filter(|actual| physical_facts::same(expected, actual));
            let actual = matches
                .next()
                .ok_or("original physical source facts missing")?;
            if matches.next().is_some() {
                return Err("original physical source facts are ambiguous".into());
            }
            mapping.insert(expected.id(), actual);
        }
        for expected in self.inventory.iter_sources() {
            let actual = mapping
                .get(expected.id())
                .ok_or("original source mapping missing")?;
            for (parent, mapped) in expected.ancestors().iter().zip(actual.ancestors()) {
                if mapping.get(parent).map(|source| source.id()) != Some(mapped) {
                    return Err("original ancestor identity or order differs".into());
                }
            }
        }
        mapping
            .get(&self.leaf)
            .copied()
            .ok_or_else(|| "original DCB source missing".into())
    }
}
