// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::Kind;
use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_export::catalog_queries::law::{LawRows, LawSnapshot};
use p4kx_extraction::{
    ArchiveWatch, DataForge, DataForgeOrigin, Filter, Record, TreeBuilder, Value as Original,
};
use serde_json::Value;

use super::producer::{LawProducer, ProducerTable};
use crate::authored_definition_witness::field;
use crate::real_archive_auto_spawns::{original::Locations, provenance::Origins};
use crate::real_archive_canonical_texts::TextIndex;
use crate::real_archive_catalog_table_parity::TestResult;
use crate::real_archive_law_definitions::verify_law_projection;
use crate::real_archive_security_manifests::verify_manifest;

#[derive(Clone, Copy)]
pub(super) struct Family {
    pub(super) kind: Kind,
    source: &'static str,
    pub(super) path: &'static str,
}

const INFRACTIONS: Family = Family {
    kind: Kind::Infractions,
    source: "InfractionDefinition",
    path: "/definitions/infractions",
};
const SETS: Family = Family {
    kind: Kind::InfractionSets,
    source: "InfractionSet",
    path: "/definitions/infractionSets",
};
const JURISDICTIONS: Family = Family {
    kind: Kind::Jurisdictions,
    source: "Jurisdiction",
    path: "/definitions/jurisdictions",
};
const SECURITY: Family = Family {
    kind: Kind::SecurityNetworkManifests,
    source: "SecurityNetworkManifest",
    path: "/definitions/securityNetworkManifests",
};
pub(super) const FAMILIES: [Family; 4] = [INFRACTIONS, SETS, JURISDICTIONS, SECURITY];

#[derive(Default)]
struct Records<'source> {
    declared: bool,
    owners: Vec<Record<'source>>,
}

pub(super) struct OriginalLaws<'source> {
    infractions: Records<'source>,
    infraction_sets: Records<'source>,
    jurisdictions: Records<'source>,
    security: Records<'source>,
}

impl<'source> OriginalLaws<'source> {
    pub(super) fn read(forge: &'source DataForge<'_>, watch: &ArchiveWatch) -> TestResult<Self> {
        if forge.record(u32::MAX).is_some() {
            return Err("expected one physical index outside this original DataForge".into());
        }
        let mut result = Self {
            infractions: Records::default(),
            infraction_sets: Records::default(),
            jurisdictions: Records::default(),
            security: Records::default(),
        };
        for structure in forge.structs() {
            watch.poll()?;
            let name = structure
                .name()
                .map_err(|_| "unreadable original source declaration")?;
            if let Some(family) = result.lookup(name) {
                family.declared = true;
            }
        }
        for owner in forge.records() {
            watch.poll()?;
            let name = owner
                .type_name()
                .map_err(|_| "unreadable original source family")?;
            if let Some(family) = result.lookup(name) {
                family.owners.push(owner);
            }
        }
        for family in [
            &mut result.infractions,
            &mut result.infraction_sets,
            &mut result.jurisdictions,
            &mut result.security,
        ] {
            family
                .owners
                .sort_by_cached_key(|owner| (owner.guid().to_string(), owner.index()));
        }
        if [
            &result.infractions,
            &result.infraction_sets,
            &result.jurisdictions,
            &result.security,
        ]
        .iter()
        .all(|family| family.owners.is_empty())
        {
            return Err(
                "no original law or security Record in the selected installed Build".into(),
            );
        }
        Ok(result)
    }

    fn lookup(&mut self, source_type: &str) -> Option<&mut Records<'source>> {
        match source_type {
            name if name == INFRACTIONS.source => Some(&mut self.infractions),
            name if name == SETS.source => Some(&mut self.infraction_sets),
            name if name == JURISDICTIONS.source => Some(&mut self.jurisdictions),
            name if name == SECURITY.source => Some(&mut self.security),
            _ => None,
        }
    }

    pub(super) fn filters(&self) -> TestResult<(Filter, Option<Filter>)> {
        let law = folder_filter(
            self.infractions
                .owners
                .iter()
                .chain(&self.infraction_sets.owners)
                .chain(&self.jurisdictions.owners),
        )?;
        let Some(law) = law else {
            let security = folder_filter(self.security.owners.iter())?
                .ok_or("no original law or security Record scope")?;
            return Ok((security, None));
        };
        let mut separate_security = false;
        for owner in &self.security.owners {
            separate_security |= !law.matches(owner.record_path()?);
        }
        let security = if separate_security {
            folder_filter(self.security.owners.iter())?
        } else {
            None
        };
        Ok((law, security))
    }

    pub(super) fn verify_absence(&self, sdk: &LawSnapshot<'_>) -> TestResult {
        self.infractions
            .verify_empty(INFRACTIONS, table(sdk.infractions.as_ref())?)?;
        self.infraction_sets
            .verify_empty(SETS, table(sdk.infraction_sets.as_ref())?)?;
        self.jurisdictions
            .verify_empty(JURISDICTIONS, table(sdk.jurisdictions.as_ref())?)?;
        self.security
            .verify_empty(SECURITY, table(sdk.security_network_manifests.as_ref())?)
    }

    pub(super) fn verify(
        &self,
        producer: &LawProducer,
        forge: &'source DataForge<'source>,
        origin: &DataForgeOrigin,
        watch: &ArchiveWatch,
    ) -> TestResult<[usize; 4]> {
        let law = Witness::new(producer.document(INFRACTIONS), forge, origin, watch)?;
        let security = Witness::new(producer.document(SECURITY), forge, origin, watch)?;
        Ok([
            law.compare(INFRACTIONS, &self.infractions, producer.table(INFRACTIONS)?)?,
            law.compare(SETS, &self.infraction_sets, producer.table(SETS)?)?,
            law.compare(
                JURISDICTIONS,
                &self.jurisdictions,
                producer.table(JURISDICTIONS)?,
            )?,
            security.compare(SECURITY, &self.security, producer.table(SECURITY)?)?,
        ])
    }
}

fn folder_filter<'records, 'source: 'records>(
    mut owners: impl Iterator<Item = &'records Record<'source>>,
) -> TestResult<Option<Filter>> {
    let Some(first) = owners.next() else {
        return Ok(None);
    };
    let first = first.record_path()?.replace('\\', "/");
    let (parent, _) = first
        .rsplit_once('/')
        .ok_or("law Record requires a source folder")?;
    let mut folder = parent;
    for owner in owners {
        let path = owner.record_path()?.replace('\\', "/");
        while path
            .get(..folder.len())
            .is_none_or(|prefix| !prefix.eq_ignore_ascii_case(folder))
            || path.as_bytes().get(folder.len()) != Some(&b'/')
        {
            folder = folder
                .rsplit_once('/')
                .ok_or("law Records lack a common source folder")?
                .0;
        }
    }
    if folder.is_empty() || folder.contains(['*', '?']) {
        return Err("law scope requires a literal source directory".into());
    }
    Ok(Some(Filter::new(&format!("{folder}/*"))))
}

impl Records<'_> {
    fn verify_empty<Row>(&self, family: Family, table: &LawRows<Row>) -> TestResult {
        self.verify_selection(family, table.availability, table.rows.len(), 0)
    }

    fn verify_selection(
        &self,
        family: Family,
        availability: DatasetAvailability,
        actual: usize,
        expected: usize,
    ) -> TestResult {
        let available = self.declared || !self.owners.is_empty();
        let availability_matches = matches!(
            (available, availability),
            (true, DatasetAvailability::Available) | (false, DatasetAvailability::Absent),
        );
        if !availability_matches || actual != expected {
            return Err(format!(
                "{} law availability or row census differs from the original source",
                family.source
            )
            .into());
        }
        Ok(())
    }
}

struct Witness<'catalog, 'source> {
    forge: &'source DataForge<'source>,
    origins: Origins<'catalog>,
    texts: TextIndex<'catalog>,
    watch: &'catalog ArchiveWatch,
}

impl<'catalog, 'original> Witness<'catalog, 'original> {
    fn new(
        catalog: &'catalog Value,
        forge: &'original DataForge<'original>,
        origin: &DataForgeOrigin,
        watch: &'catalog ArchiveWatch,
    ) -> TestResult<Self> {
        Ok(Self {
            forge,
            origins: Origins::read(catalog, origin)?,
            texts: TextIndex::new(catalog)?,
            watch,
        })
    }

    fn compare(
        &self,
        family: Family,
        original: &Records<'original>,
        table: ProducerTable<'_>,
    ) -> TestResult<usize> {
        original.verify_selection(
            family,
            table.availability,
            table.rows.len(),
            original.owners.len(),
        )?;
        for (owner, row) in original.owners.iter().zip(table.rows) {
            self.watch.poll()?;
            if row.pointer("/recordIndex/value").and_then(Value::as_u64)
                != Some(u64::from(owner.index()))
                || row.pointer("/guid/value").and_then(Value::as_str)
                    != Some(owner.guid().to_string().as_str())
                || row.pointer("/recordPath/value").and_then(Value::as_str)
                    != Some(owner.record_path()?)
                || row.pointer("/sourceType/value").and_then(Value::as_str) != Some(family.source)
            {
                return Err(format!(
                    "{} Full producer physical identity or ordering differs",
                    family.source
                )
                .into());
            }
        }
        if let (Some(owner), Some(row)) = (original.owners.first(), table.rows.first()) {
            self.verify_representative(family, owner, row)?;
        }
        Ok(table.rows.len())
    }
    fn verify_representative(
        &self,
        family: Family,
        owner: &Record<'original>,
        row: &Value,
    ) -> TestResult {
        self.watch.poll()?;
        let tree = TreeBuilder::new()
            .build(owner)
            .map_err(|_| "read a representative original law Record")?;
        if family.kind == SECURITY.kind {
            verify_manifest(self.forge, tree.root(), row)?;
            let locations = Locations::read(tree.root());
            for name in ["isNeutralTerritory", "teleportPlayerOut"] {
                if let Some(value @ Original::Bool(_)) = tree.field(name) {
                    self.origins.occurrence(
                        field(row, name)?,
                        tree.record_index(),
                        locations.ordinal(value)?,
                        "$value",
                    )?;
                }
            }
        } else {
            verify_law_projection(
                self.forge,
                &tree,
                family.kind,
                row,
                &self.origins,
                &self.texts,
            )?;
        }
        self.watch.poll()?;
        Ok(())
    }
}

fn table<Row>(value: Option<&LawRows<Row>>) -> TestResult<&LawRows<Row>> {
    value.ok_or_else(|| "requested law SDK family was omitted".into())
}
