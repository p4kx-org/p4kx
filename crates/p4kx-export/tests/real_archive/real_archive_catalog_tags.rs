// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Build-bound comparison of physical Tag definitions, root arrays and selected Entity tags.

use std::env;
use std::error::Error;
use std::fmt;
use std::io::Write as _;

use p4kx_export::catalog_queries::tags::TagDeclarationFamily;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ParsedCatalogQueries, ProvenanceMode,
};
use p4kx_extraction::{Archive, ArchiveWatch, Build, DataForge, DataForgeEntry, TagTree};
use p4kx_testkit::{real_archive_key, real_archive_path};

#[path = "catalog_tags/compare.rs"]
mod compare;

const MAX_RECORDS: usize = 2_000_000;

pub(super) type Result<T = ()> = std::result::Result<T, Failure>;

pub(super) struct Failure {
    stage: &'static str,
    cause: Option<Box<dyn Error + Send + Sync>>,
}

impl Failure {
    pub(super) const fn check(stage: &'static str) -> Self {
        Self { stage, cause: None }
    }

    fn source<E: Error + Send + Sync + 'static>(stage: &'static str, error: E) -> Self {
        Self {
            stage,
            cause: Some(Box::new(error)),
        }
    }
}

impl fmt::Debug for Failure {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_struct("TagOracleFailure")
            .field("stage", &self.stage)
            .finish_non_exhaustive()
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(out, "tag oracle failed at {}", self.stage)
    }
}

impl Error for Failure {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.cause
            .as_deref()
            .map(|error| error as &(dyn Error + 'static))
    }
}

pub(super) const fn ensure(value: bool, stage: &'static str) -> Result {
    if value {
        Ok(())
    } else {
        Err(Failure::check(stage))
    }
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn actual_tags_roots_paths_and_selected_entity_fields_match_the_installed_build() -> Result {
    let path = real_archive_path().map_err(|error| Failure::source("archive-path", error))?;
    let key = real_archive_key().map_err(|error| Failure::source("archive-key", error))?;
    let archive = Archive::open_with_key(path, Some(key))
        .map_err(|error| Failure::source("archive-open", error))?;
    let watch = ArchiveWatch::new(&archive);
    watch
        .check()
        .map_err(|error| Failure::source("archive-change", error))?;
    let entry =
        DataForgeEntry::read(&archive).map_err(|error| Failure::source("dcb-read", error))?;
    let forge = entry
        .open()
        .map_err(|error| Failure::source("dcb-open", error))?;
    ensure(
        forge.records().len() <= MAX_RECORDS,
        "record-inventory-budget",
    )?;
    let identity = identified_build(&archive)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )
    .map_err(|error| Failure::source("query-session", error))?
    .with_provenance_mode(ProvenanceMode::MarkersOnly);
    let parsed = session
        .parsed(None)
        .map_err(|error| Failure::source("query-parse", error))?;
    let definitions = verify_definitions(&parsed, &forge, &watch, identity)?;
    let entities = verify_entities(&parsed, &forge, identity)?;
    let paths = verify_paths(&parsed, &forge, identity)?;
    watch
        .check()
        .map_err(|error| Failure::source("archive-change", error))?;
    writeln!(std::io::stderr().lock(), "Tag source oracle (MarkersOnly): {} definitions, {} databases, {} sampled Entities, {} nonempty Entity arrays, {} paths, {} unresolved source slots",
        definitions.definitions, definitions.databases, entities.sampled, entities.nonempty, paths,
        definitions.unresolved + entities.unresolved).map_err(|error| Failure::source("aggregate-report", error))?;
    Ok(())
}

fn identified_build(archive: &Archive) -> Result<&Build> {
    let identity = archive
        .build()
        .ok_or_else(|| Failure::check("build-identity"))?;
    let expected =
        env::var("P4KX_NEW_SDK_BUILD").map_err(|error| Failure::source("expected-build", error))?;
    ensure(
        !expected.is_empty()
            && expected.bytes().all(|byte| byte.is_ascii_digit())
            && identity.change_number() == expected,
        "expected-build-identity",
    )?;
    for value in [
        identity.branch(),
        identity.version(),
        identity.change_number(),
        identity.build_id(),
    ] {
        ensure(!value.trim().is_empty(), "complete-build-identity")?;
    }
    Ok(identity)
}

fn verify_definitions(
    parsed: &ParsedCatalogQueries<'_>,
    forge: &DataForge<'_>,
    watch: &ArchiveWatch,
    identity: &Build,
) -> Result<compare::DefinitionCounts> {
    parsed
        .with_tag_declarations(
            TagDeclarationFamily::All,
            CatalogRecordSelection::All,
            None,
            |snapshot| {
                ensure(
                    snapshot.build.as_ref() == Some(identity),
                    "query-build-identity",
                )?;
                let definitions = snapshot
                    .definitions
                    .as_ref()
                    .ok_or_else(|| Failure::check("tag-definitions"))?;
                let roots = snapshot
                    .roots
                    .as_ref()
                    .ok_or_else(|| Failure::check("tag-roots"))?;
                require_available(definitions.availability, definitions.rows.len())?;
                require_available(roots.availability, roots.rows.len())?;
                compare::definitions(
                    forge,
                    &definitions.rows,
                    &roots.rows,
                    &snapshot.coverage,
                    watch,
                )
            },
        )
        .map_err(|error| Failure::source("tag-query", error))?
}

fn verify_entities(
    parsed: &ParsedCatalogQueries<'_>,
    forge: &DataForge<'_>,
    identity: &Build,
) -> Result<compare::EntityCounts> {
    parsed
        .with_entity_tags(CatalogRecordSelection::All, None, |snapshot| {
            ensure(
                snapshot.build.as_ref() == Some(identity),
                "query-build-identity",
            )?;
            ensure(
                snapshot.coverage.unreadable_headers.is_empty(),
                "unclassified-entity-source",
            )?;
            require_available(snapshot.availability, snapshot.rows.len())?;
            compare::entities(forge, &snapshot.rows)
        })
        .map_err(|error| Failure::source("entity-query", error))?
}

fn verify_paths(
    parsed: &ParsedCatalogQueries<'_>,
    forge: &DataForge<'_>,
    identity: &Build,
) -> Result<usize> {
    let tree = TagTree::build(forge);
    parsed
        .with_tag_paths(CatalogRecordSelection::All, None, |snapshot| {
            ensure(
                snapshot.build.as_ref() == Some(identity),
                "query-build-identity",
            )?;
            ensure(snapshot.graph_inventory_complete(), "tag-graph-coverage")?;
            require_available(snapshot.availability, snapshot.rows.len())?;
            compare::paths(&tree, &snapshot.rows)?;
            Ok(tree.len())
        })
        .map_err(|error| Failure::source("path-query", error))?
}

const fn require_available(availability: DatasetAvailability, rows: usize) -> Result {
    ensure(
        rows == 0 || matches!(availability, DatasetAvailability::Available),
        "dataset-availability",
    )
}
