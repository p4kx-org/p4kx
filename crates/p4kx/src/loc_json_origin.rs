// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use anyhow::Result;
use p4kx_export::Language;
use p4kx_extraction::{
    Archive, Entry, EntryDirectoryOrigins, FieldOrigin, FieldOrigins, FieldPath, ProvenanceMode,
    SourceUses,
};
use serde::Serialize;

use super::LanguagesJson;
use crate::json::QueryOrigins;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Report<T> {
    #[serde(flatten)]
    data: T,
    #[serde(flatten)]
    origins: QueryOrigins,
}

pub(super) fn languages<'entry>(
    archive: &Archive,
    listed: &[(Language, &'entry Entry)],
    data: LanguagesJson<'entry>,
    mode: ProvenanceMode,
) -> Result<Report<LanguagesJson<'entry>>> {
    let uses = SourceUses::with_compact_use_refs_for(mode);
    let mut fields = FieldOrigins::new();
    put(&mut fields, "/archive", uses.origin(&[], true))?;
    for (index, (_, entry)) in listed.iter().enumerate() {
        let observed = EntryDirectoryOrigins::observe(archive, entry, uses.clone())?;
        for field in ["code", "folder", "entry"] {
            put(
                &mut fields,
                &format!("/languages/{index}/{field}"),
                observed.path_origin().clone(),
            )?;
        }
    }
    let consulted = uses.observe_root_directory_paths(archive)?;
    let complete = consulted.is_some();
    let inputs: Vec<_> = consulted.into_iter().collect();
    put(&mut fields, "/languages", uses.origin(&inputs, complete))?;
    finish(data, fields, &uses)
}

fn put(fields: &mut FieldOrigins, path: &str, origin: FieldOrigin) -> Result<()> {
    fields.insert(FieldPath::parse(path)?, origin)?;
    Ok(())
}

fn finish<T>(data: T, field_origins: FieldOrigins, uses: &SourceUses) -> Result<Report<T>> {
    Ok(Report {
        data,
        origins: QueryOrigins::from_inventory(field_origins, uses.freeze()?),
    })
}
