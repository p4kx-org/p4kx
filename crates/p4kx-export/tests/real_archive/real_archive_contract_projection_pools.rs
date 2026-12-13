// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, HashSet};

use p4kx_export::catalog_queries::{
    CanonicalText, CatalogRecordCoverage, DatasetAvailability, EntitySpawnPool, GameTextRef,
    LocationQuery, PublishedNpcPool, ShipSpawnPool,
};
use p4kx_extraction::{Archive, Build, SourceInventory};
use serde::Serialize;
use serde_json::Value;

use super::markers::{Markers, Sequence};
use super::{
    OrderedRows, OwnerScope, RowDigest, ScopedTextProof, TestResult, fingerprint,
    require_marker_inventory, wire_row,
};
use crate::catalog_capture::CatalogCapture;
use crate::real_archive_catalog_table_parity::{
    Projection, RetainedOriginClosure, digest_parity::WireDigest,
};

pub(super) const LOCATIONS: &str = "/contractLocationQueries";

pub(super) const PATHS: [&str; 4] = [
    "/contractEntitySpawns",
    "/contractNpcSpawns",
    "/contractShipSpawns",
    LOCATIONS,
];

#[derive(Default)]
pub(super) struct Content(BTreeMap<ContentId, WireDigest>);
type ContentId = [u8; "00000000-0000-0000-0000-000000000000".len()];

impl Content {
    pub(super) fn merge(&mut self, rows: &[impl Serialize]) -> TestResult<Sequence> {
        let mut ordered = OrderedRows::in_wire_order();
        let mut previous = None;
        for row in rows {
            let wire = wire_row(row)?;
            let id: ContentId = wire
                .get("guid")
                .and_then(Value::as_str)
                .ok_or("missing mission content GUID")?
                .as_bytes()
                .try_into()?;
            if previous.as_ref().is_some_and(|prior| prior >= &id) {
                return Err("a mission context returned duplicate or unordered content IDs".into());
            }
            let digest = fingerprint(wire)?;
            ordered.append_row(digest)?;
            if *self.0.entry(id).or_insert(digest) != digest {
                return Err(format!(
                    "mission owner families disagree on the marker payload for {}",
                    std::str::from_utf8(&id)?
                )
                .into());
            }
            previous = Some(id);
        }
        Sequence::read(&ordered, rows.len())
    }

    pub(super) fn digest(&self, markers: bool) -> TestResult<RowDigest> {
        let mut ordered = OrderedRows::in_wire_order();
        if markers {
            ordered.use_marker_projection()?;
        }
        for &row in self.0.values() {
            ordered.append_row(row)?;
        }
        Ok(ordered.finish())
    }
}

#[derive(Default)]
pub(super) struct Pools {
    entities: Content,
    npcs: Content,
    ships: Content,
    locations: Content,
}

impl Pools {
    pub(super) fn check_subset(&self, selected: &Self) -> TestResult {
        for (path, (selected, complete)) in PATHS.into_iter().zip([
            (&selected.entities, &self.entities),
            (&selected.npcs, &self.npcs),
            (&selected.ships, &self.ships),
            (&selected.locations, &self.locations),
        ]) {
            if selected
                .0
                .iter()
                .any(|(id, row)| complete.0.get(id) != Some(row))
            {
                return Err(
                    format!("{path}: selected content differs from the complete query").into(),
                );
            }
        }
        Ok(())
    }

    pub(super) fn merge(
        &mut self,
        entities: &[EntitySpawnPool],
        npcs: &[PublishedNpcPool],
        ships: &[ShipSpawnPool],
        locations: &[LocationQuery],
        registry: &[CanonicalText<'_, GameTextRef>],
        texts: &mut ScopedTextProof,
    ) -> TestResult<Markers> {
        let markers = Markers::from_pools([
            self.entities.merge(entities)?,
            self.npcs.merge(npcs)?,
            self.ships.merge(ships)?,
            self.locations.merge(locations)?,
        ]);
        let names = npcs
            .iter()
            .flat_map(|pool| &pool.groups)
            .flat_map(|group| &group.options)
            .filter_map(|option| option.embedded_name.as_ref());
        let wanted: HashSet<_> = names
            .flat_map(|name| {
                [
                    name.given_name.value(),
                    name.given_last_name.value(),
                    name.given_nick_name.value(),
                ]
            })
            .flatten()
            .map(GameTextRef::as_str)
            .collect();
        let selected = super::TextRows::select(registry, wanted)?;
        texts.retain_markers(&[] as &[Value], &selected)?;
        Ok(markers)
    }

    pub(super) fn finish(&self) -> TestResult<PoolRows> {
        Ok(PoolRows([
            self.entities.digest(false)?,
            self.npcs.digest(true)?,
            self.ships.digest(false)?,
            self.locations.digest(false)?,
        ]))
    }
}

pub(super) struct PoolRows([RowDigest; 4]);

impl PoolRows {
    pub(super) fn project<'s>(
        &self,
        capture: &mut CatalogCapture<Projection<'s>>,
        origins: &'s RetainedOriginClosure,
    ) {
        let [entities, npcs, ships, locations] = self.0;
        let projections = [
            Projection::StreamRows(entities),
            Projection::NpcSpawnRows(npcs, origins),
            Projection::StreamRows(ships),
            Projection::StreamRows(locations),
        ];
        for (path, projection) in PATHS.into_iter().zip(projections) {
            capture.project(path, projection);
        }
    }

    pub(super) fn counts(&self) -> [usize; 4] {
        self.0.map(|row| row.count)
    }

    pub(super) fn verify(&self, observed: &Value) -> TestResult {
        for (path, count) in PATHS.into_iter().zip(self.counts()) {
            if observed.pointer(path) != Some(&Value::from(count)) {
                return Err(
                    format!("{path}: missing or incomplete canonical content array").into(),
                );
            }
        }
        Ok(())
    }
}

pub(super) fn check_context(
    archive: &Archive,
    scope: &OwnerScope,
    build: Option<&Build>,
    state: DatasetAvailability,
    coverage: &CatalogRecordCoverage,
    inventory: &SourceInventory,
) -> TestResult {
    require_marker_inventory(inventory)?;
    if build != archive.build()
        || !matches!(state, DatasetAvailability::Available)
        || !coverage.unreadable_headers.is_empty()
        || !coverage.unreadable_bodies.is_empty()
        || !coverage.incomplete_fields.is_empty()
        || coverage.skipped_leftovers != scope.skipped
    {
        return Err("incomplete physical mission context coverage".into());
    }
    Ok(())
}

#[test]
fn content_union_rejects_disagreement_and_duplicates_within_one_owner_family() -> TestResult {
    use serde::de::DeserializeSeed as _;
    use serde_json::json;
    let a = json!({"guid":"00000000-0000-0000-0000-00000000000a", "weight":3});
    let b = json!({"guid":"00000000-0000-0000-0000-00000000000b", "weight":1});
    let mut content = Content::default();
    let first = content.merge(std::slice::from_ref(&b))?;
    let second = content.merge(&[&a, &b])?;
    assert_eq!(
        first,
        content.merge(std::slice::from_ref(&b))?,
        "the per-owner receipt excludes rows contributed only by other owners"
    );
    assert_ne!(first, second, "overlapping owner slices remain distinct");
    assert!(
        content.merge(&[&a, &a]).is_err(),
        "a family publishes each ID once"
    );
    assert!(
        content.merge(&[&b, &a]).is_err(),
        "each family preserves content order"
    );
    assert!(
        content
            .merge(&[json!({"guid":"00000000-0000-0000-0000-00000000000b", "weight":2})])
            .is_err(),
        "a conflicting duplicate cannot silently replace the winning payload"
    );

    let rows = content.digest(false)?;
    assert_eq!(
        rows.deserialize(json!([a, b]))?,
        json!(2),
        "shared content is emitted once in canonical order"
    );
    assert!(
        rows.deserialize(json!([b, a])).is_err(),
        "the retained order is checked independently"
    );
    Ok(())
}

#[test]
fn npc_pools_require_original_uses_for_embedded_names_only() -> TestResult {
    use crate::real_archive_catalog_table_parity::project_full_value;
    use serde::de::DeserializeSeed as _;
    use serde_json::json;

    let plain = json!({"guid":"00000000-0000-0000-0000-000000000001",
        "groups":[{"options":[{"embeddedName":null}]}]});
    let named = json!({"guid":"00000000-0000-0000-0000-000000000002",
    "groups":[{"options":[{"embeddedName":{"givenName":{
        "state":"present","value":"name","containsEncryptedSource":true,
        "sourceSetComplete":true,"sourceUsesRefs":["original"]
    }}}]}]});
    let mut marker = named.clone();
    project_full_value(&mut marker)?;
    let mut content = Content::default();
    let original = content.merge(&[&plain, &marker])?;
    let mut changed = marker.clone();
    *changed
        .pointer_mut("/groups/0/options/0/embeddedName/givenName/containsEncryptedSource")
        .ok_or("embedded name marker")? = Value::Bool(false);
    assert_ne!(
        original,
        Content::default().merge(&[&plain, &changed])?,
        "a changed encryption marker changes the owner receipt"
    );
    let digest = content.digest(true)?;
    let read = |uses: Value| -> TestResult<(usize, usize)> {
        let origins = RetainedOriginClosure::default();
        let rows = Projection::NpcSpawnRows(digest, &origins);
        rows.deserialize(json!([plain, named]))?;
        let mut capture = CatalogCapture::default();
        origins.project(&mut capture);
        let sources = r#"[{"id":"generator","ancestors":[]}]"#;
        let bytes = format!(r#"{{"provenance":{{"sources":{sources},"uses":{uses}}}}}"#);
        origins.counts(&capture.read(bytes.as_bytes())?)
    };
    assert_eq!(
        read(json!([{"id":"original","source":"generator"}]))?,
        (1, 1),
        "the named pool closes through its physical source"
    );
    assert!(
        read(json!([])).is_err(),
        "a matching marker cannot hide a missing name use"
    );
    Ok(())
}
