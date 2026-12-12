// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, hash_map::Entry};

use p4kx_extraction::{
    DataForge, DataForgeEntry, DataForgeOrigin, Guid, InputScope, SourceInput, SourceInventory,
    SourceLocation, SourceScope, SourceUseRef, SourceUseRole, SourceUses,
};

use crate::real_archive_catalog_table_parity::TestResult;

pub(crate) struct GuidHeaders<'source> {
    original: DataForge<'source>,
    uses: SourceUses,
    dataforge: SourceScope,
    references: HashMap<u32, SourceUseRef>,
}

impl<'source> GuidHeaders<'source> {
    pub(crate) fn new(entry: &'source DataForgeEntry) -> TestResult<Self> {
        let DataForgeOrigin::Archive(origin) = entry.origin() else {
            return Err("the DataForge Entry has no original Archive binding".into());
        };
        let uses = SourceUses::with_compact_coordinates();
        let dataforge = uses.observe(SourceInput::Archive(origin), InputScope::Payload)?;
        Ok(Self {
            original: entry.open()?,
            uses,
            dataforge,
            references: HashMap::new(),
        })
    }

    pub(crate) fn reference(&mut self, record_index: u32, guid: Guid) -> TestResult<&SourceUseRef> {
        if self
            .original
            .record(record_index)
            .is_none_or(|record| record.guid() != guid)
        {
            return Err("a selected definition differs from its stored Record GUID".into());
        }
        let reference = match self.references.entry(record_index) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => entry.insert(
                self.dataforge
                    .at(
                        SourceLocation::Subresource {
                            namespace: "dataforgeRecordHeader".to_owned(),
                            indices: vec![u64::from(record_index)],
                            field: "guid".to_owned(),
                        },
                        SourceUseRole::Payload,
                    )?
                    .reference()
                    .clone(),
            ),
        };
        Ok(reference)
    }

    pub(crate) fn inventory(self) -> TestResult<SourceInventory> {
        Ok(self.uses.freeze()?)
    }
}
