// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use anyhow::{Result, anyhow};
use p4kx_extraction::{
    Archive, Assessment, Entry, EntryDirectoryOrigins, FieldOrigins, SourceUses, TextureGroup,
    TextureGroups,
};
use serde::ser::{Error as _, SerializeSeq};
use serde::{Serialize, Serializer};

use crate::cli_provenance::ProvenanceArg;
use crate::json::{EntryJson, QueryOrigins};

pub(crate) struct EntryRows<'archive> {
    archive: &'archive Archive,
    selection: Selection<'archive>,
    mode: ProvenanceArg,
}

enum Selection<'archive> {
    Physical(&'archive [&'archive Entry]),
    Grouped(&'archive TextureGroups),
}

impl<'archive> EntryRows<'archive> {
    pub(crate) const fn physical(
        archive: &'archive Archive,
        entries: &'archive [&'archive Entry],
        mode: ProvenanceArg,
    ) -> Self {
        Self {
            archive,
            mode,
            selection: Selection::Physical(entries),
        }
    }

    pub(crate) const fn grouped(
        archive: &'archive Archive,
        groups: &'archive TextureGroups,
        mode: ProvenanceArg,
    ) -> Self {
        Self {
            archive,
            mode,
            selection: Selection::Grouped(groups),
        }
    }
}

impl Serialize for EntryRows<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut sequence = serializer.serialize_seq(None)?;
        match self.selection {
            Selection::Physical(entries) => {
                for entry in entries {
                    let row = EntryRow::read(self.archive, entry, None, self.mode)
                        .map_err(S::Error::custom)?;
                    sequence.serialize_element(&row)?;
                }
            }
            Selection::Grouped(groups) => {
                for (index, entry) in self.archive.entries().iter().enumerate() {
                    if !groups.is_part(index) {
                        let row =
                            EntryRow::read(self.archive, entry, groups.group_of(index), self.mode)
                                .map_err(S::Error::custom)?;
                        sequence.serialize_element(&row)?;
                    }
                }
            }
        }
        sequence.end()
    }
}

#[derive(Serialize)]
struct EntryRow<'archive> {
    #[serde(flatten)]
    entry: EntryJson<'archive>,
    #[serde(flatten)]
    origins: Assessment<QueryOrigins>,
}

impl<'archive> EntryRow<'archive> {
    fn read(
        archive: &'archive Archive,
        entry: &'archive Entry,
        group: Option<&TextureGroup>,
        mode: ProvenanceArg,
    ) -> Result<Self> {
        let mut row = EntryJson::from(entry);
        let mut observed = mode.evidence().assess(|| -> Result<_> {
            let uses = SourceUses::with_compact_use_refs_for(mode.checked()?);
            let header = EntryDirectoryOrigins::observe(archive, entry, uses.clone())?;
            Ok((uses, header, Vec::new()))
        })?;
        if let Some(group) = group {
            let mut paths = Vec::with_capacity(group.parts().len());
            if let Assessment::Checked((_, _, parts)) = &mut observed {
                parts.reserve(group.parts().len());
            }
            for position in group.parts() {
                let part = archive
                    .entries()
                    .get(position)
                    .ok_or_else(|| anyhow!("missing original texture part"))?;
                if let Assessment::Checked((uses, _, parts)) = &mut observed {
                    parts.push(EntryDirectoryOrigins::observe(archive, part, uses.clone())?);
                }
                paths.push(part.path());
            }
            row = row.grouped(group.compressed_size(), group.uncompressed_size(), paths);
        }
        let origins = observed.try_map(|(uses, header, parts)| -> Result<_> {
            let mut fields = FieldOrigins::new();
            if group.is_some() {
                header.write_group(&mut fields, "", row.metadata(), &parts)?;
            } else {
                header.write(&mut fields, "", row.metadata())?;
            }
            Ok(QueryOrigins::from_inventory(fields, uses.freeze()?))
        })?;
        Ok(Self {
            entry: row,
            origins,
        })
    }
}
