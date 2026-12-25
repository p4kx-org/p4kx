// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Physical Ship identities, localized names, playability and cargo totals.

use super::{DatasetAvailability, ValueSelection};
pub use crate::ship_base::ShipCargoValues;
use p4kx_extraction::{Build, EvidenceStatus, Guid, Language, LocalizationNote, SourcedValue};

use super::equipment::{EquipmentSnapshot, ShipSourceDependencyCoverage};
use crate::Playability;
use crate::catalog_text_contract::{CanonicalText, GameTextRef, PublicNameRef};
use crate::ship_base::CargoByUse;

/// Ship index rows and the public names reached by the selected Records.
pub type ShipIndexSnapshot<'source> =
    EquipmentSnapshot<'source, ShipIndexRow<'source>, ShipSourceDependencyCoverage>;

/// Selected identity and cargo fields of one physical Ship Record.
#[derive(Debug)]
pub struct ShipIndexRow<'source> {
    pub(super) record_index: SourcedValue<u32>,
    pub(super) guid: SourcedValue<Guid>,
    pub(super) class_name: SourcedValue<&'source str>,
    pub(super) name: SourcedValue<PublicNameRef>,
    pub(super) manufacturer_guid: SourcedValue<Guid>,
    pub(super) attachment_tags: SourcedValue<&'source str>,
    pub(super) playability: SourcedValue<Playability>,
    pub(super) cargo_scu: SourcedValue<f64>,
    pub(super) cargo_by_use: CargoByUse,
    pub(super) cargo_scu_complete: bool,
    pub(super) cargo_grids_with_issue: SourcedValue<u64>,
}

impl<'source> ShipIndexRow<'source> {
    /// Borrows cargo capacity by role, separating freight from dedicated storage.
    #[must_use]
    pub const fn cargo_by_use(&self) -> &CargoByUse {
        &self.cargo_by_use
    }

    /// Borrows the physical Record index within this DataForge.
    #[must_use]
    pub const fn record_index(&self) -> &SourcedValue<u32> {
        &self.record_index
    }

    /// Borrows the original Ship GUID, which can occur on multiple Records.
    #[must_use]
    pub const fn guid(&self) -> &SourcedValue<Guid> {
        &self.guid
    }

    /// Borrows the normalized class name from the selected Record header.
    #[must_use]
    pub const fn class_name(&self) -> &SourcedValue<&'source str> {
        &self.class_name
    }

    /// Borrows the public-name reference for lookup in this snapshot.
    #[must_use]
    pub const fn name(&self) -> &SourcedValue<PublicNameRef> {
        &self.name
    }

    /// Borrows the manufacturer GUID stored on the selected vehicle component.
    #[must_use]
    pub const fn manufacturer_guid(&self) -> &SourcedValue<Guid> {
        &self.manufacturer_guid
    }

    /// Borrows the original unsplit attachment tags offered to Paint ports.
    #[must_use]
    pub const fn attachment_tags(&self) -> &SourcedValue<&'source str> {
        &self.attachment_tags
    }

    /// Borrows the canonical playability decision and its evidence.
    #[must_use]
    pub const fn playability(&self) -> &SourcedValue<Playability> {
        &self.playability
    }

    /// Borrows the known capacity from the default Loadout in SCU.
    #[must_use]
    pub const fn cargo_scu(&self) -> &SourcedValue<f64> {
        &self.cargo_scu
    }

    /// Returns whether all reached grids and cargo ports contributed reliably.
    #[must_use]
    pub const fn cargo_scu_complete(&self) -> bool {
        self.cargo_scu_complete
    }

    /// Borrows the count of reached grids whose capacity could not be calculated.
    #[must_use]
    pub const fn cargo_grids_with_issue(&self) -> &SourcedValue<u64> {
        &self.cargo_grids_with_issue
    }
}

/// Ship index rows with local names and no dependency or source assessment.
pub type ShipIndexValues<'source> = ShipValues<'source, ShipIndexValue<'source>>;

/// Physical Ship rows and the local texts reached by this query.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct ShipValues<'source, Row> {
    /// Build of the Archive.
    pub build: Option<Build>,
    /// Presence of the entity declaration or selected rows.
    pub availability: DatasetAvailability,
    /// Physical Ships in the same order as the checked query.
    pub rows: Vec<Row>,
    /// Public names reached by the selected Ships.
    pub public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    /// Game texts reached by the selected Ships.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Requested languages in query order.
    pub requested_languages: Vec<Language>,
    /// Requested languages with available files.
    pub available_languages: Vec<Language>,
    /// Problems encountered reading the selected translations.
    pub localization_notes: Vec<LocalizationNote>,
    /// Physical selection diagnostics.
    pub selection: ValueSelection,
    /// Selected Records whose root Loadout failed to resolve.
    pub failed_roots: Vec<u32>,
    /// Values cannot certify completeness or unencrypted inputs.
    pub evidence: EvidenceStatus,
}

/// Physical Ship identity and selected game values.
#[derive(Debug)]
#[non_exhaustive]
pub struct ShipIndexValue<'source> {
    /// Physical index within this DataForge.
    pub record_index: u32,
    /// Original GUID, which may occur on multiple Records.
    pub guid: Guid,
    /// Normalized class name.
    pub class_name: &'source str,
    /// Name reference into the result's public names.
    pub name: SourcedValue<PublicNameRef>,
    /// Manufacturer declared by the vehicle.
    pub manufacturer_guid: SourcedValue<Guid>,
    /// Unsplit attachment tags.
    pub attachment_tags: SourcedValue<&'source str>,
    /// Playability when a decision was possible.
    pub playability: Option<Playability>,
    /// Reached capacities, potentially partial even when present.
    pub cargo: ShipCargoValues,
    /// Source and dependency checks skipped for this Ship.
    pub evidence: EvidenceStatus,
}

#[cfg(test)]
#[path = "ship_index_tests.rs"]
mod tests;
