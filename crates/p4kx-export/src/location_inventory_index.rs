// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet};

use p4kx_extraction::Guid;

use super::{InventoryLocationRedirect, LocationInventory};
use crate::catalog_queries::{CatalogRecordReference, DefinitionStatus};

/// An authored route within one inventory declaration, independent of observed player access.
#[derive(Debug)]
#[non_exhaustive]
pub enum InventoryRoute<'a> {
    /// The location is registered and has no declared outgoing redirect.
    NoRedirect,
    /// The chain ends at a registered location with no further redirect.
    Redirected {
        /// One matching final link. Its markers describe that link alone.
        destination: &'a CatalogRecordReference,
        /// Number of distinct edges followed.
        hops: usize,
    },
    /// No registration for this location was found in the declaration.
    NotRegistered(Guid),
    /// A missing or unreadable input prevents a unique answer at this location.
    Incomplete(Guid),
    /// Registrations or redirects disagree at this location.
    Conflict(Guid),
    /// Following the redirects revisited this location.
    Cycle(Guid),
}

#[derive(Debug, Default)]
struct Entries<'a> {
    registrations: Vec<(usize, &'a CatalogRecordReference)>,
    redirects: Vec<(usize, &'a InventoryLocationRedirect)>,
}

/// A GUID lookup over the original slots of one physical inventory owner.
#[derive(Debug)]
pub struct LocationInventoryIndex<'a> {
    entries: BTreeMap<Guid, Entries<'a>>,
    registrations_complete: bool,
    redirect_sources_complete: bool,
}

impl LocationInventory<'_> {
    /// Indexes original slots once for repeated registration and redirect lookups.
    #[must_use]
    pub fn location_index(&self) -> LocationInventoryIndex<'_> {
        let mut entries = BTreeMap::<Guid, Entries<'_>>::new();
        let mut registrations_complete = self.locations().value().is_some();
        for (ordinal, slot) in self.locations().value().into_iter().flatten().enumerate() {
            let Some(link) = slot.value().and_then(|row| row.location().value()) else {
                registrations_complete = false;
                continue;
            };
            let Some(guid) = original_guid(link) else {
                registrations_complete = false;
                continue;
            };
            entries
                .entry(guid)
                .or_default()
                .registrations
                .push((ordinal, link));
        }
        let redirects = self.location_redirects().value();
        let mut redirect_sources_complete = redirects.is_some();
        for (ordinal, slot) in redirects.into_iter().flatten().enumerate() {
            let Some(row) = slot.value() else {
                redirect_sources_complete = false;
                continue;
            };
            let Some(guid) = row.location().value().and_then(original_guid) else {
                redirect_sources_complete = false;
                continue;
            };
            entries
                .entry(guid)
                .or_default()
                .redirects
                .push((ordinal, row));
        }
        LocationInventoryIndex {
            entries,
            registrations_complete,
            redirect_sources_complete,
        }
    }
}

impl<'a> LocationInventoryIndex<'a> {
    /// Returns every matching registration ordinal in source order.
    pub fn registration_slots(&self, location: Guid) -> impl Iterator<Item = usize> + '_ {
        self.entries
            .get(&location)
            .into_iter()
            .flat_map(|rows| rows.registrations.iter().map(|(ordinal, _)| *ordinal))
    }

    /// Returns every matching outgoing redirect ordinal in source order.
    pub fn redirect_slots(&self, location: Guid) -> impl Iterator<Item = usize> + '_ {
        self.entries
            .get(&location)
            .into_iter()
            .flat_map(|rows| rows.redirects.iter().map(|(ordinal, _)| *ordinal))
    }

    /// Follows explicit redirects while checking physical target identity at every hop.
    ///
    /// An unidentified registration or redirect source could affect any route in this owner.
    #[must_use]
    pub fn resolve(&self, location: Guid) -> InventoryRoute<'a> {
        if !self.redirect_sources_complete || !self.registrations_complete {
            return InventoryRoute::Incomplete(location);
        }
        let mut current = location;
        let mut incoming = None;
        let mut visited = BTreeSet::new();
        loop {
            let Some(rows) = self.entries.get(&current) else {
                return InventoryRoute::NotRegistered(current);
            };
            let next = match rows.next(current, incoming) {
                Ok(next) => next,
                Err(issue) => return issue,
            };
            let Some((guid, destination)) = next else {
                return incoming.map_or(InventoryRoute::NoRedirect, |destination| {
                    InventoryRoute::Redirected {
                        destination,
                        hops: visited.len(),
                    }
                });
            };
            if !visited.insert(current) {
                return InventoryRoute::Cycle(current);
            }
            incoming = Some(destination);
            current = guid;
        }
    }
}

impl<'a> Entries<'a> {
    fn next(
        &self,
        location: Guid,
        incoming: Option<&CatalogRecordReference>,
    ) -> Result<Option<(Guid, &'a CatalogRecordReference)>, InventoryRoute<'a>> {
        let Some((_, first)) = self.registrations.first() else {
            return Err(InventoryRoute::NotRegistered(location));
        };
        let owner = physical(first).ok_or(InventoryRoute::Incomplete(location))?;
        for link in self
            .registrations
            .iter()
            .skip(1)
            .map(|(_, link)| *link)
            .chain(incoming)
        {
            if physical(link).ok_or(InventoryRoute::Incomplete(location))? != owner {
                return Err(InventoryRoute::Conflict(location));
            }
        }
        let mut edge = None;
        for (_, row) in &self.redirects {
            let source = row
                .location()
                .value()
                .and_then(physical)
                .ok_or(InventoryRoute::Incomplete(location))?;
            if source != owner {
                return Err(InventoryRoute::Conflict(location));
            }
            let target = row
                .inventory_location()
                .value()
                .ok_or(InventoryRoute::Incomplete(location))?;
            let identity = physical(target).ok_or(InventoryRoute::Incomplete(location))?;
            if edge.is_some_and(|(prior, _)| prior != identity) {
                return Err(InventoryRoute::Conflict(location));
            }
            edge.get_or_insert((identity, target));
        }
        Ok(edge.map(|((guid, _), target)| (guid, target)))
    }
}

fn original_guid(link: &CatalogRecordReference) -> Option<Guid> {
    link.guid.value().map(|guid| guid.0)
}

fn physical(link: &CatalogRecordReference) -> Option<(Guid, u32)> {
    if !matches!(link.status(), DefinitionStatus::Present) {
        return None;
    }
    Some((original_guid(link)?, *link.target_record_index().value()?))
}
