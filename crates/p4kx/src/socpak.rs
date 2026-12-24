// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::process::ExitCode;

use anyhow::{Context as _, Result};
use p4kx_extraction::{
    Archive, Assessment, AudioConversion, Entry, FieldOrigins, FieldPath, InputScope,
    ProvenanceMode, SourceInput, SourceLocation, SourceUse, SourceUseRole, SourceUses,
    TextureConversion,
};
use serde::Serialize;

use crate::cli::{SocpakAction, SocpakArgs, SocpakSource};
use crate::cli_provenance::ProvenanceArg;
use crate::entry_listing_json::EntryRows;
use crate::extract::{self, Settings};
use crate::json::{self, QueryOrigins};
use crate::{container_selection, exit, filter_pair, list, verify};

#[derive(Serialize)]
struct ListJson<'a> {
    archive: String,
    containers: Vec<String>,
    entries: EntryRows<'a>,
    #[serde(flatten)]
    origins: Assessment<QueryOrigins>,
}

struct ListOrigins {
    fields: FieldOrigins,
    uses: SourceUses,
    route: Vec<SourceUse>,
}

impl ListOrigins {
    fn new(mode: ProvenanceMode) -> Self {
        Self {
            fields: FieldOrigins::new(),
            uses: SourceUses::with_compact_use_refs_for(mode),
            route: Vec::new(),
        }
    }

    fn retain(
        &mut self,
        parent: &Archive,
        entry: &Entry,
        has_child: bool,
        position: usize,
    ) -> Result<()> {
        let original = parent
            .observed_entry(entry)
            .context("selected container is not an Entry of its owning Archive")?;
        let complete = original.ancestors().all(|ancestor| ancestor.is_some());
        let scope = self.uses.observe(
            SourceInput::ArchiveView(original),
            InputScope::ArchiveDirectoryMetadata,
        )?;
        let location = || SourceLocation::Metadata {
            field: "path".into(),
        };
        self.route
            .push(scope.at(location(), SourceUseRole::Payload)?);
        let origin = self.uses.origin(&self.route, complete);
        self.fields.insert(
            FieldPath::parse(&format!("/containers/{position}"))?,
            origin,
        )?;
        let _ = self.route.pop();
        if has_child {
            self.route
                .push(scope.at(location(), SourceUseRole::Selector)?);
        }
        Ok(())
    }

    fn finish(mut self) -> Result<QueryOrigins> {
        let chain = self
            .uses
            .origin_with_origins(self.fields.iter().map(|(_, origin)| origin), true)?;
        self.fields
            .insert(FieldPath::parse("/containers")?, chain)?;
        self.fields
            .insert(FieldPath::parse("/archive")?, self.uses.origin(&[], true))?;
        Ok(QueryOrigins::from_inventory(
            self.fields,
            self.uses.freeze()?,
        ))
    }
}

/// Runs the selected `p4kx socpak` action.
pub(crate) fn run(args: &SocpakArgs, as_json: bool, mode: ProvenanceArg) -> Result<ExitCode> {
    match &args.action {
        SocpakAction::List(source) => list_container(source, as_json, mode),
        SocpakAction::Verify {
            source,
            filter,
            exclude,
        } => {
            let container = open(source, None)?;
            let entries = filter_pair::verification(&container, filter.as_deref(), exclude)?;
            verify::execute(&container, &entries, as_json, mode)
        }
        SocpakAction::Extract {
            source,
            filter,
            exclude,
            out,
            conflict,
            convert,
            verify,
        } => {
            mode.checked()?;
            let container = open(source, None)?;
            let entries = extracted(&container, filter.as_deref(), exclude, *convert)?;
            let settings = Settings {
                out: out.as_deref(),
                conflict: *conflict,
                convert: *convert,
                textures: TextureConversion {
                    merge: true,
                    png: Some(0),
                    keep_raw: false,
                },
                audio: AudioConversion::Ogg,
                verify: *verify,
                threads: None,
                cancel_after: None,
            };
            extract::execute(&container, &entries, &settings, as_json)
        }
    }
}

/// Returns the Entries of `container` that `p4kx socpak extract` writes: those the Filter `text`
/// matches, or all of them without a Filter, without those `exclude` matches; with `convert`,
/// notes the excluded parts of textures that stay. Exclusion Filters without a Filter act on all
/// Entries, the glob `*`.
fn extracted<'a>(
    container: &'a Archive,
    text: Option<&str>,
    exclude: &[String],
    convert: bool,
) -> Result<Vec<&'a Entry>> {
    match text {
        Some(text) => filter_pair::extracting(container, text, exclude, convert),
        None if exclude.is_empty() => Ok(container.entries().iter().collect()),
        None => filter_pair::extracting(container, "*", exclude, convert),
    }
}

/// Opens the Archive and each selected container in order.
fn open(
    source: &SocpakSource,
    mut listing: Option<(&mut Vec<String>, &mut Assessment<ListOrigins>)>,
) -> Result<Archive> {
    let mut current = crate::key::open(&source.archive)?;
    for (position, path) in source.containers.iter().enumerate() {
        let entry = container_selection::select(&current, path, position)?;
        if let Some((names, proof)) = &mut listing {
            if let Assessment::Checked(origins) = proof {
                origins.retain(
                    &current,
                    entry,
                    position + 1 < source.containers.len(),
                    position,
                )?;
            }
            names.push(entry.path().to_owned());
        }
        current = current.open_container(entry)?;
    }
    Ok(current)
}
fn list_container(source: &SocpakSource, as_json: bool, mode: ProvenanceArg) -> Result<ExitCode> {
    let mut containers = Vec::new();
    let mut proof = if as_json {
        Some(mode.assess(|mode| Ok(ListOrigins::new(mode)))?)
    } else {
        None
    };
    let container = open(
        source,
        proof.as_mut().map(|origins| (&mut containers, origins)),
    )?;
    let entries: Vec<_> = container.entries().iter().collect();
    if let Some(proof) = proof {
        json::print(&ListJson {
            archive: json::path(container.path()),
            containers,
            entries: EntryRows::physical(&container, &entries, mode),
            origins: proof.try_map(ListOrigins::finish)?,
        })?;
    } else {
        list::print_table(&entries)?;
    }
    Ok(ExitCode::from(exit::SUCCESS))
}
