// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::sync::Arc;

use p4kx_assembly::PaintTagIndex;
use p4kx_extraction::{CancelToken, FieldOrigin, FieldOrigins, SourcedValue};
use rayon::prelude::*;

use crate::catalog_v3::tag_catalog::{CapturedTags, TagDependencies};
use crate::contract::{Item, Paint};
use crate::contract_entities::PaintFieldOrigins;
use crate::guid_text::{CatalogGuid, GuidText};
use crate::paint_port::VehicleFacts;
use crate::{CatalogError, ExportAccountingError, PaintSummary};

#[path = "paint_appearance.rs"]
mod appearance;
#[path = "paint_canonical_links.rs"]
mod links;
#[path = "paint_matching.rs"]
mod matching;

pub use appearance::{PaintAppearance, PaintPaletteSlot};
pub(crate) use links::{PaintLink, ProjectedPaint, link_origin};
pub(crate) use matching::{PaintOwner, PaintRequirements, PaintValueMatches, ShipPaintMatches};

const PAINT_TYPE: &str = "Paints";

/// Returns whether `kind` is the `AttachDef.Type` of a paint, ignoring ASCII case.
pub(crate) const fn is_paint_type(kind: &str) -> bool {
    kind.eq_ignore_ascii_case(PAINT_TYPE)
}

/// Returns whether the selected item is a paint.
pub(crate) fn is_paint(item: &Item<'_>) -> bool {
    item.paint.item_type.is_some_and(is_paint_type)
}

/// The paints of a catalog and what was counted deriving them.
pub(crate) struct Paints<'f> {
    pub(crate) ledger: crate::export_ledger::ExportLedger,
    pub(crate) failures: Vec<crate::CatalogReadFailure<'f>>,
    pub(crate) list: Vec<Paint>,
    pub(crate) summary: PaintSummary,
    pub(crate) unreadable_files: Vec<String>,
}

/// Returns the paints among `items` with the ships of `vehicles` they fit.
///
/// A paint is an item whose `AttachDef.Type` is `Paints`. It fits a ship when a paint port of the
/// ship accepts it: every tag in the port's required tags is among the paint's `Tags` or above
/// one of them in the tag tree, and every tag in the paint's own `RequiredTags` is among the
/// port's tags and the ship Record's `AttachDef.Tags` or above one of them. The ports are the
/// `SItemPortDef` entries of the ship's Record and the `ItemPort` elements of its vehicle
/// implementation.
///
/// # Errors
///
/// Returns [`CatalogError::Cancelled`] once `cancel` is cancelled.
pub(crate) fn paints<'f>(
    context: &CapturedTags<'_, 'f>,
    tags: Option<TagDependencies<'f>>,
    items: &[Item<'_>],
    vehicles: &[VehicleFacts],
    sources: &crate::export_ledger::ExportLedger,
    cancel: Option<&CancelToken>,
) -> Result<Paints<'f>, CatalogError> {
    let candidates: Vec<_> = items
        .iter()
        .filter(|item| is_paint(item))
        .map(PaintCandidate::read)
        .collect::<Result<_, _>>()?;
    let mut ledger = crate::paint_ledger::inputs(
        sources,
        candidates
            .iter()
            .map(|candidate| candidate.owner.record_index),
        vehicles,
    )?;
    if candidates.is_empty() != tags.is_none() {
        return Err(ExportAccountingError::ConflictingTagTrace.into());
    }
    let Some(tags) = tags else {
        return Ok(Paints {
            ledger,
            failures: Vec::new(),
            list: Vec::new(),
            summary: PaintSummary::default(),
            unreadable_files: Vec::new(),
        });
    };
    let matches = ShipPaintMatches::read(vehicles)?;
    let mut unreadable_files: Vec<_> = vehicles
        .iter()
        .filter_map(|vehicle| vehicle.implementation.unreadable.clone())
        .collect();
    let unreadable = unreadable_files.len();
    unreadable_files.sort_unstable();
    unreadable_files.dedup();
    ledger.merge(tags.ledger);
    let index = PaintTagIndex::new(tags.tree.tree());
    let mut paints: Vec<Paint> = candidates
        .par_iter()
        .map(|candidate| {
            let ProjectedPaint { row, .. } =
                candidate.project_canonical(&matches, &index, context, vehicles, cancel)?;
            Ok::<_, CatalogError>(row)
        })
        .collect::<Result<_, _>>()?;
    paints.sort_by_cached_key(|paint| paint.item_guid.text());
    let summary = summarise(&paints, unreadable);
    Ok(Paints {
        ledger,
        failures: tags.failures,
        list: paints,
        summary,
        unreadable_files,
    })
}

pub(crate) struct PaintCandidate<'item, 'source> {
    owner: PaintOwner,
    item_guid_origin: &'item FieldOrigin,
    compatibility_origin: Option<&'item FieldOrigin>,
    appearance: Option<&'item Arc<PaintAppearance>>,
    tags: &'item [&'source str],
    required_tags: &'item [&'source str],
}

impl<'item, 'source> PaintCandidate<'item, 'source> {
    pub(crate) fn read(item: &'item Item<'source>) -> Result<Self, CatalogError> {
        if is_paint(item) && item.paint.original.is_none() {
            return Err(ExportAccountingError::MissingFieldInspection.into());
        }
        let header = item.source().source();
        let record_index = header
            .record_index()
            .value()
            .copied()
            .ok_or(ExportAccountingError::MissingFieldInspection)?;
        let mut candidate = Self::from_authored(
            record_index,
            &header.guid,
            &item.paint.tags,
            &item.paint.required_tags,
        )?;
        candidate.compatibility_origin = item.paint.original.as_ref();
        candidate.appearance = item.paint.appearance.as_ref();
        Ok(candidate)
    }

    pub(crate) fn from_authored(
        record_index: u32,
        guid: &'item SourcedValue<CatalogGuid>,
        tags: &'item [&'source str],
        required_tags: &'item [&'source str],
    ) -> Result<Self, CatalogError> {
        let item_guid = guid
            .value()
            .copied()
            .ok_or(ExportAccountingError::MissingFieldInspection)?;
        Ok(Self {
            owner: PaintOwner {
                record_index,
                guid: item_guid,
            },
            item_guid_origin: guid.origin(),
            compatibility_origin: None,
            appearance: None,
            tags,
            required_tags,
        })
    }

    pub(crate) const fn record_index(&self) -> u32 {
        self.owner.record_index
    }

    pub(crate) const fn with_appearance(
        mut self,
        appearance: Option<&'item Arc<PaintAppearance>>,
    ) -> Self {
        self.appearance = appearance;
        self
    }

    pub(crate) const fn with_compatibility_origin(mut self, origin: &'item FieldOrigin) -> Self {
        self.compatibility_origin = Some(origin);
        self
    }

    fn project_ordered(&self, accepted: impl Iterator<Item = PaintOwner>) -> Paint {
        Paint {
            item_guid: self.owner.guid,
            appearance: self.appearance.cloned(),
            ship_guids: accepted.map(|ship| ship.guid).collect(),
            field_origins: PaintFieldOrigins {
                item_guid: self.item_guid_origin.clone(),
                ship_guids: FieldOrigins::new(),
            },
        }
    }
}

fn summarise(paints: &[Paint], unreadable_vehicles: usize) -> PaintSummary {
    let with_paints: HashSet<GuidText> = paints
        .iter()
        .flat_map(|paint| paint.ship_guids.iter().map(|guid| guid.text()))
        .collect();
    let assigned = paints
        .iter()
        .filter(|paint| !paint.ship_guids.is_empty())
        .count();
    PaintSummary {
        paints: paints.len(),
        assigned,
        unassigned: paints.len().saturating_sub(assigned),
        ships: with_paints.len(),
        unreadable_vehicles,
    }
}
