// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{Build, EvidenceStatus, Language, LocalizationNote, SourcedValue};

use super::{
    BlueprintDefinition, BlueprintDependencyCoverage, BlueprintPresentation, BlueprintTier,
    BlueprintUnsupportedRanges,
};
use crate::catalog_queries::values_only;
use crate::catalog_queries::{DatasetAvailability, ValueSelection};
use crate::catalog_text_contract::{CanonicalText, GameTextRef, PublicNameRef};
use crate::guid_text::CatalogGuid;

/// Physical selection results from the dependencies needed for Blueprint presentation.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct BlueprintDependencySelection {
    /// Crafting-global defaults and exclusions.
    pub globals: ValueSelection,
    /// Dismantle candidates requested by selected products.
    pub dismantle: ValueSelection,
    /// Category records with a referenced GUID.
    pub categories: ValueSelection,
}

impl BlueprintDependencySelection {
    pub(super) fn physical(dependencies: BlueprintDependencyCoverage) -> Self {
        Self {
            globals: ValueSelection::physical(dependencies.globals),
            dismantle: ValueSelection::physical(dependencies.dismantle),
            categories: ValueSelection::physical(dependencies.categories),
        }
    }
}

/// Physical Blueprint data and presentation without field origins or dependency assessment.
#[derive(Debug)]
#[non_exhaustive]
#[must_use]
pub struct BlueprintValues<'source> {
    /// Build of the Archive.
    pub build: Option<Build>,
    /// Presence of the Blueprint Record family in the schema.
    pub availability: DatasetAvailability,
    /// Definitions ordered by GUID and physical Record index.
    pub definitions: Vec<BlueprintDefinition<'source>>,
    /// Tiers in original order for each selected owner.
    pub tiers: Vec<BlueprintTier>,
    /// Derived category, default and dismantle choices for each owner.
    pub presentations: Vec<BlueprintPresentation<SourcedValue<CatalogGuid>>>,
    /// Public names reached by the selected owners.
    pub public_names: Vec<CanonicalText<'source, PublicNameRef>>,
    /// Protected texts reached by the selected owners.
    pub game_texts: Vec<CanonicalText<'source, GameTextRef>>,
    /// Requested languages, including absent locales.
    pub requested_languages: Vec<Language>,
    /// Requested languages whose locale payloads were read.
    pub available_languages: Vec<Language>,
    /// Problems encountered reading the selected translations.
    pub localization_notes: Vec<LocalizationNote>,
    /// Unreadable records and excluded leftovers among the owners.
    pub selection: ValueSelection,
    /// Physical selection failures encountered while deriving presentation.
    pub dependencies: BlueprintDependencySelection,
    /// Unrecognized modifier ranges associated with their physical owners.
    pub unsupported_ranges: Vec<BlueprintUnsupportedRanges<'source>>,
    /// Field and dependency assessment status.
    pub evidence: EvidenceStatus,
}

impl<'source> BlueprintValues<'source> {
    /// Resolves a protected text among the selected owners' translations.
    #[must_use]
    pub fn game_text(
        &self,
        reference: &GameTextRef,
    ) -> Option<&CanonicalText<'source, GameTextRef>> {
        values_only::game_text(&self.game_texts, reference)
    }

    /// Resolves a public name among the selected owners' translations.
    #[must_use]
    pub fn public_name(
        &self,
        reference: &PublicNameRef,
    ) -> Option<&CanonicalText<'source, PublicNameRef>> {
        values_only::public_name(&self.public_names, reference)
    }
}
