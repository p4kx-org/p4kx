// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

use p4kx_extraction::{
    CancelToken, Guid, RecordTree, SourceLocation, SourceUseRole, SourceUses, SourceValue,
    SourcedValue,
};

use crate::CatalogError;
use crate::catalog_origins::CatalogOrigins;
use crate::guid_text::CatalogGuid;
use crate::record_header_field::RecordHeaderField;
use crate::resource_group::{self, ResourceMemberships};

pub(crate) type GroupGuids = SourcedValue<Vec<SourcedValue<CatalogGuid>>>;

/// Distinct group identities in canonical order, independent of physical source positions.
#[derive(Default)]
pub(crate) struct MembershipValues {
    by_resource: HashMap<Guid, Vec<CatalogGuid>>,
}

impl MembershipValues {
    pub(crate) fn add(
        &mut self,
        tree: &RecordTree<'_>,
        cancel: Option<&CancelToken>,
    ) -> Result<(), CatalogError> {
        let group = CatalogGuid(tree.guid());
        let key = group.text();
        resource_group::visit_resources(tree, cancel, |member| {
            if let Some((_, resource)) = member {
                let groups = self.by_resource.entry(resource).or_default();
                if let Err(index) = groups.binary_search_by_key(&key, |guid| guid.text()) {
                    groups.insert(index, group);
                }
            }
        })
    }

    pub(crate) fn project(&self, resource: Guid, sources: &SourceUses) -> GroupGuids {
        let groups = self
            .by_resource
            .get(&resource)
            .map_or(&[][..], Vec::as_slice);
        let values = groups
            .iter()
            .map(|&group| sources.value(SourceValue::Present(group), &[], false))
            .collect();
        sources.value(SourceValue::Present(values), &[], false)
    }
}

/// Binds every selected membership to its actual group GUID and authored list position.
pub(crate) fn values(
    memberships: ResourceMemberships,
    origins: &CatalogOrigins,
    resource_index: u32,
) -> Result<GroupGuids, CatalogError> {
    let selector = origins.dataforge.at(
        RecordHeaderField::Guid.location(resource_index),
        SourceUseRole::Selector,
    )?;
    let mut all_uses = vec![selector.clone()];
    let mut values = Vec::with_capacity(memberships.members.len());
    for member in memberships.members {
        let mut uses = vec![selector.clone()];
        for source in member.sources {
            uses.push(origins.dataforge.at(
                RecordHeaderField::Guid.location(source.record_index),
                SourceUseRole::Payload,
            )?);
            uses.push(origins.dataforge.at(
                SourceLocation::DataForge {
                    record_index: source.record_index,
                    field: format!("resources[{}]", source.position),
                },
                SourceUseRole::Selector,
            )?);
        }
        all_uses.extend(uses.iter().cloned());
        values.push(
            origins
                .uses
                .value(SourceValue::Present(member.group), &uses, true),
        );
    }
    Ok(origins.uses.value(
        SourceValue::Present(values),
        &all_uses,
        memberships.complete,
    ))
}
