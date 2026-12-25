// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

use p4kx_extraction::{
    CancelToken, EvidenceMode, Guid, SourceUse, SourceUseRole, SourceValue, SourcedValue,
};
use schemars::JsonSchema;
use serde::Serialize;

use super::{Candidate, NavigationStatus, companion_inputs};
use crate::CatalogError;
use crate::catalog_read::original::{EntryXml, PhysicalEntryRef};
use crate::guid_text::CatalogGuid;
use crate::schema_fields::every_field_required;
use crate::starmap_xml::{Node, Root};

const OWNER: &str = "CryGUID";
const AREA: &str = "ActionAreaId";
const TARGET: &str = "StarMapRecordGUID";

/// One physical `NavPoint` occurrence and its independently authored attributes.
#[derive(Debug, Clone, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
#[schemars(transform = every_field_required)]
#[non_exhaustive]
pub struct NavigationPoint {
    /// The physical companion member inside the placement's container.
    pub entry: SourcedValue<PhysicalEntryRef>,
    /// Original `NavPoint` node ordinal within this member.
    pub node_index: SourcedValue<u32>,
    /// Owning Entity identifier from the companion.
    pub entity_guid: SourcedValue<CatalogGuid>,
    /// Independently authored action area identifier.
    pub action_area_id: SourcedValue<CatalogGuid>,
    /// Target Record identifier, which can name a preset or an object.
    pub star_map_record_guid: SourcedValue<CatalogGuid>,
    /// Authored permanence flag.
    pub permanent: SourcedValue<bool>,
    /// Ordered location name hashes, including repeated and invalid declarations.
    pub name_hashes: SourcedValue<Vec<SourcedValue<u32>>>,
}

impl NavigationPoint {
    pub(super) fn check(&self, owner: Guid) -> NavigationStatus {
        match self.action_area_id.value() {
            Some(area) if area.get() != owner => NavigationStatus::Conflicting,
            Some(_) if self.star_map_record_guid.value().is_some() => NavigationStatus::Matched,
            _ => NavigationStatus::Invalid,
        }
    }
}

pub(super) fn collect(
    xml: &EntryXml<'_, '_, '_>,
    member: &SourcedValue<PhysicalEntryRef>,
    wanted: &HashMap<Guid, usize>,
    rows: &mut HashMap<Guid, Vec<Candidate>>,
    cancel: Option<&CancelToken>,
) -> Result<bool, CatalogError> {
    let mut found = false;
    let mut complete = true;
    for entity in xml
        .root()
        .children()
        .filter(|node| node.name().eq_ignore_ascii_case("Entity"))
    {
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(CatalogError::Cancelled);
        }
        found = true;
        let owner = typed(xml, entity, OWNER, guid)?;
        let Some(id) = owner.value().map(|value| value.get()) else {
            complete = false;
            continue;
        };
        let mut has_point = false;
        for point in entity
            .children()
            .filter(|node| node.name().eq_ignore_ascii_case("NavPoint"))
        {
            has_point = true;
            if wanted.contains_key(&id) {
                rows.entry(id)
                    .or_default()
                    .push(read(xml, member, entity, &owner, point)?);
            }
        }
        complete &= has_point;
    }
    Ok(found && complete)
}

fn read(
    xml: &EntryXml<'_, '_, '_>,
    entry: &SourcedValue<PhysicalEntryRef>,
    entity: Root<'_>,
    owner: &SourcedValue<CatalogGuid>,
    point: Root<'_>,
) -> Result<Candidate, CatalogError> {
    let node = xml.node_source(point)?;
    let sources = xml.capture().source_uses();
    let selected = (sources.evidence_mode() == EvidenceMode::Checked)
        .then(|| node.selected())
        .transpose()?;
    let selectors = selectors(xml, entity, point, selected.as_ref())?;
    let mut hashes = Vec::new();
    let mut names = selected.as_slice().to_vec();
    let mut has_list = false;
    for list in point
        .children()
        .filter(|node| node.name().eq_ignore_ascii_case("LocationName"))
    {
        has_list = true;
        names.extend(companion_inputs::node(xml, list)?);
        for name in list
            .children()
            .filter(|node| node.name().eq_ignore_ascii_case("name"))
        {
            names.extend(companion_inputs::node(xml, name)?);
            hashes.push(typed(xml, name, "hash", |raw| raw.parse().ok())?);
        }
    }
    let name_hashes = if has_list {
        SourceValue::Present(hashes)
    } else {
        SourceValue::Absent
    };
    Ok(Candidate {
        point: NavigationPoint {
            entry: entry.clone(),
            node_index: sources.value(
                SourceValue::Present(node.index()),
                selected.as_slice(),
                true,
            ),
            entity_guid: owner.clone(),
            action_area_id: typed(xml, point, AREA, guid)?,
            star_map_record_guid: typed(xml, point, TARGET, guid)?,
            permanent: typed(xml, point, "Permanent", |raw| match raw {
                "1" | "true" => Some(true),
                "0" | "false" => Some(false),
                _ => None,
            })?,
            name_hashes: sources.value(name_hashes, &names, true),
        },
        selectors,
    })
}

fn selectors(
    xml: &EntryXml<'_, '_, '_>,
    entity: Root<'_>,
    point: Root<'_>,
    selected: Option<&SourceUse>,
) -> Result<Vec<SourceUse>, CatalogError> {
    let Some(selected) = selected else {
        return Ok(Vec::new());
    };
    Ok(vec![
        xml.attribute_source(entity, OWNER)?
            .observe(SourceUseRole::Selector)?,
        selected.clone(),
        xml.attribute_source(point, AREA)?
            .observe(SourceUseRole::Selector)?,
        xml.attribute_source(point, TARGET)?
            .observe(SourceUseRole::Selector)?,
    ])
}

fn guid(value: &str) -> Option<CatalogGuid> {
    super::super::document::parse_guid(value).map(CatalogGuid)
}

fn typed<T>(
    xml: &EntryXml<'_, '_, '_>,
    node: Root<'_>,
    field: &'static str,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Result<SourcedValue<T>, CatalogError> {
    let mut values = node
        .attributes()
        .filter(|(key, _)| key.eq_ignore_ascii_case(field));
    let raw = values.next();
    let unique = values.next().is_none();
    let state = match raw {
        _ if !unique => SourceValue::Invalid,
        None => SourceValue::Absent,
        Some((_, text)) => parse(text.trim()).map_or(SourceValue::Invalid, SourceValue::Present),
    };
    let source = companion_inputs::attribute(xml, node, field, SourceUseRole::Conversion)?;
    Ok(xml
        .capture()
        .source_uses()
        .value(state, source.as_slice(), unique))
}
