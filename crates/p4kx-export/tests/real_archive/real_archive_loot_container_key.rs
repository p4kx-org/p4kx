// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;

use p4kx_export::catalog_queries::loot::{
    self, LootAncestorSelection, LootContainer, LootContainerQuery, LootContainerSnapshot,
    LootContainerStatus,
};
use p4kx_export::catalog_queries::starmap::{
    self, ContainerSystemRoot, StarmapDefinitionFamily, StarmapDefinitionRows,
    StarmapDefinitionSelection,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, Guid};
use serde::{Deserialize, Serialize};

use crate::real_archive_catalog_table_parity::{self as parity, TestResult};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::{real_archive_marker_sequence, real_archive_verification};

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ContainerKey {
    system_entry: u32,
    config: String,
    container: String,
    ancestor_record: u32,
}

impl ContainerKey {
    fn query(&self) -> TestResult<LootContainerQuery<'_>> {
        Ok(LootContainerQuery::new(
            self.system_entry,
            self.config.parse()?,
            &self.container,
            LootAncestorSelection::RecordIndex(self.ancestor_record),
        ))
    }
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Observation {
    build: [String; 4],
    row_sha256: String,
    system_entry: u32,
    seed_entry: u32,
    containing_entry: u32,
    document_entry: u32,
}

fn observation(
    archive: &Archive,
    selected: LootContainerSnapshot,
    key: &ContainerKey,
) -> TestResult<Observation> {
    parity::require_marker_inventory(&selected.source_inventory)?;
    let build = archive.build().ok_or("missing Loot Build")?;
    if selected.build.as_ref() != Some(build)
        || selected.status != LootContainerStatus::Found
        || selected.requested_aliases != [key.ancestor_record]
    {
        return Err("expected a complete physical Loot occurrence and its unique parent".into());
    }
    let row = selected.row.ok_or("missing Loot row")?;
    let source = selected.occurrence.ok_or("missing Loot occurrence")?;
    if source.system_entry_index != key.system_entry {
        return Err("the resolved Loot occurrence belongs to a different system root".into());
    }
    Ok(Observation {
        build: real_archive_marker_sequence::identity(build).map(str::to_owned),
        row_sha256: parity::marker_digest(&row)?,
        system_entry: source.system_entry_index,
        seed_entry: source.seed_entry_index,
        containing_entry: source.containing_entry_index,
        document_entry: source.document_entry_index,
    })
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Claim {
    key: ContainerKey,
    expected: Observation,
}

fn unique_parent(parsed: &ParsedCatalogQueries<'_>, guid: Guid) -> TestResult<Option<u32>> {
    let selection = StarmapDefinitionSelection::new(
        StarmapDefinitionFamily::Objects,
        CatalogRecordSelection::Guid(guid),
    );
    parsed.with_starmap_definitions(selection, None, |snapshot| {
        let StarmapDefinitionRows::Objects(objects) = snapshot.rows else {
            return Err("expected Starmap objects".into());
        };
        if !snapshot.coverage.unreadable_headers.is_empty()
            || !snapshot.coverage.unreadable_bodies.is_empty()
        {
            return Err("incomplete physical parent selection".into());
        }
        match objects.as_slice() {
            [] => Err("resolved Loot parent has no admitted Starmap object".into()),
            [object] => Ok(Some(
                *object
                    .source
                    .record_index()
                    .value()
                    .ok_or("missing parent index")?,
            )),
            _ => Ok(None),
        }
    })?
}

fn nominate(archive: &Archive, rows: &[LootContainer]) -> TestResult<Option<Claim>> {
    let roots = starmap::read_container_system_roots(archive, None)?;
    let session =
        CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    for row in rows {
        let Some(parent) = row.starmap_object_guid.value() else {
            continue;
        };
        let Some(ancestor_record) = unique_parent(&parsed, parent.get())? else {
            continue;
        };
        let folder = row.system.value().ok_or("missing Loot system")?;
        let root = roots
            .roots
            .iter()
            .find(|root| {
                root.system
                    .value()
                    .is_some_and(|name| name.as_str() == folder.as_str())
            })
            .and_then(ContainerSystemRoot::selected_entry)
            .ok_or("resolved Loot parent lacks a unique system root")?;
        let key = ContainerKey {
            system_entry: root.entry_index(),
            config: row
                .multi_config_guid
                .value()
                .ok_or("missing Loot config")?
                .get()
                .to_string(),
            container: row
                .container
                .value()
                .ok_or("missing Loot container")?
                .to_owned(),
            ancestor_record,
        };
        let selected = parsed.read_loot_container(key.query()?, None)?;
        let expected = observation(archive, selected, &key)?;
        if expected.row_sha256 != parity::marker_digest(row)? {
            return Err("the exact Loot row differs from the complete marker projection".into());
        }
        return Ok(Some(Claim { key, expected }));
    }
    Ok(None)
}

/// Checks an exact occurrence and a missing key when the list admits a physical parent.
pub(super) fn compare(archive: &Archive, rows: &[LootContainer]) -> TestResult<Option<String>> {
    let Some(claim) = nominate(archive, rows)? else {
        return Ok(None);
    };
    let key = &claim.key;
    let absent = format!("{}.p4kx-missing", key.container);
    if rows
        .iter()
        .any(|item| item.container.value() == Some(&absent))
    {
        return Err("negative Loot key occurs in the complete list".into());
    }
    let mut query = key.query()?;
    query.container = &absent;
    let missing = loot::read_loot_container(archive, query, None)?;
    parity::require_marker_inventory(&missing.source_inventory)?;
    if missing.build.as_ref() != archive.build()
        || missing.status != LootContainerStatus::NotFound
        || missing.requested_aliases != [key.ancestor_record]
        || missing.row.is_some()
        || missing.occurrence.is_some()
    {
        return Err("an absent Loot key requires a conclusive negative lookup".into());
    }
    for survey in [missing.placement_survey, missing.entity_link_survey] {
        if !survey.ok_or("missing search survey")?.source_set_complete() {
            return Err(
                "an absent Loot key requires complete placement and entity searches".into(),
            );
        }
    }
    Ok(Some(serde_json::to_string(&claim)?))
}

#[test]
#[ignore = "installed Archive and the exact Loot key from the same Build's complete comparison"]
fn installed_loot_container_cold_exact() -> TestResult {
    let claim: Claim = serde_json::from_str(&env::var("P4KX_LOOT_CONTAINER_EXPECTED")?)?;
    equipment_input::with_archive(|archive| {
        let selected = loot::read_loot_container(archive, claim.key.query()?, None)?;
        let observed = observation(archive, selected, &claim.key)?;
        if observed != claim.expected {
            return Err("physical Loot occurrence or marker row differs".into());
        }
        real_archive_verification::print_line(&format!(
            "lootContainerVerified={}",
            observed.row_sha256
        ));
        Ok(())
    })
}
