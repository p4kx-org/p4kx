// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Scoped joins from harvestable child placements to authored configuration Records.

use std::collections::BTreeMap;

use p4kx_extraction::{Archive, CancelToken, EvidenceStatus, SourceEncryption};
use serde::Serialize;

use crate::catalog_queries::{
    AssetReadError, CatalogLanguageSelection, CatalogQuerySession, ParsedCatalogQueries, ValuesOnly,
};

#[path = "harvest_placement_read.rs"]
mod read;

/// Physical declarations and owner candidates from one selected container.
#[derive(Debug)]
#[non_exhaustive]
pub struct HarvestPlacements<Marker = SourceEncryption> {
    /// Outer SOCPAK index in the root Archive.
    pub entry_index: usize,
    /// Physical descriptor index within that SOCPAK.
    pub descriptor_index: usize,
    /// Encryption marker for the descriptor.
    pub descriptor_encryption: Marker,
    /// Encryption marker for the configuration Record directory.
    pub data_forge_encryption: Marker,
    /// Harvestable Child declarations in descriptor order.
    pub placements: Vec<HarvestPlacement<Marker>>,
    /// Candidate entities keyed by physical member index, including unattached harvest declarations.
    pub entities: BTreeMap<usize, HarvestEntity<Marker>>,
}

/// Physical declarations and owner candidates without encryption or dependency assessments.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[must_use]
#[non_exhaustive]
pub struct HarvestPlacementValues {
    /// Outer SOCPAK index in the root Archive.
    pub entry_index: usize,
    /// Physical descriptor index within that SOCPAK.
    pub descriptor_index: usize,
    /// Harvestable children in descriptor order with unassessed links.
    pub placements: Vec<HarvestPlacement<EvidenceStatus>>,
    /// Candidate entity documents by physical member index.
    pub entities: BTreeMap<usize, HarvestEntity<EvidenceStatus>>,
    /// The descriptor and DataForge contributions remain unassessed.
    pub evidence: EvidenceStatus,
}

/// Original placement values preserve missing, empty and repeated attributes.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct HarvestPlacement<Marker = SourceEncryption> {
    /// `ChildObjectContainers` and `Child` ordinals in the descriptor.
    pub ordinal: (usize, usize),
    /// Original Child guid values.
    pub owner_guids: Vec<String>,
    /// Original external flags.
    pub external: Vec<String>,
    /// Original descriptor positions, local to the declaration.
    pub positions: Vec<String>,
    /// Original descriptor rotations.
    pub rotations: Vec<String>,
    /// Declared child paths and their physical candidates.
    pub containers: Vec<HarvestContainer>,
    /// Matching physical `EntXML` members by owner GUID in this container.
    pub entity_indices: Vec<usize>,
    /// Combined encryption of the descriptor and matching entities, or unassessed.
    #[serde(skip)]
    pub entity_indices_encryption: Marker,
    /// Result of checking uniqueness, target agreement and Record type.
    pub link: HarvestPlacementLink,
    /// Encryption through the first unresolved step or resolution, or unassessed.
    #[serde(rename = "evidence")]
    pub link_encryption: Marker,
}

/// One original child path and all matching physical root Entries.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct HarvestContainer {
    /// Exact original path.
    pub path: String,
    /// Matching root SOCPAK Entry indices.
    pub entries: Vec<usize>,
}

/// One physical entity document and its direct component paths.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct HarvestEntity<Marker = SourceEncryption> {
    /// Entity document encryption or unassessed status.
    #[serde(rename = "evidence")]
    pub encryption: Marker,
    /// Original `EntityCryGUID` values.
    pub owner_guids: Vec<String>,
    /// Original Entity Pos values in the entity's own frame.
    pub positions: Vec<String>,
    /// Original Entity Rotate values in the entity's own frame.
    pub rotations: Vec<String>,
    /// Declared objectContainer paths and their physical candidates.
    pub containers: Vec<HarvestContainer>,
    /// Direct harvestable multiConfigRef declarations in source order.
    pub configs: Vec<HarvestConfigReference<Marker>>,
}

/// One literal configuration selector and every matching Record.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct HarvestConfigReference<Marker = SourceEncryption> {
    /// Original multiConfigRef.
    pub guid: String,
    /// Matching Records in physical order, including unexpected types.
    pub records: Vec<HarvestConfigCandidate>,
    /// Encryption of the entity and searched Record directory, or unassessed.
    #[serde(rename = "evidence")]
    pub records_encryption: Marker,
}

/// One Record candidate for use with the selective loot reader.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct HarvestConfigCandidate {
    /// Original DataForge Record index.
    pub record_index: u32,
    /// Original Record type name.
    pub type_name: String,
}

/// First unresolved step of the scoped join, or the unique configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[non_exhaustive]
pub enum HarvestPlacementLink {
    /// Missing, malformed or zero owner GUID.
    InvalidOwner,
    /// Multiple owner declarations or matching entity documents.
    AmbiguousOwner,
    /// No matching entity document.
    MissingEntity,
    /// A target is missing or its path has no physical candidate.
    MissingContainer,
    /// More than one declaration or physical container candidate.
    AmbiguousContainer,
    /// The two declarations refer to different physical Entries.
    DifferentContainer,
    /// No multiConfigRef declaration.
    MissingConfig,
    /// The configuration GUID is malformed or zero.
    InvalidConfig,
    /// Multiple configuration declarations or matching Records.
    AmbiguousConfig,
    /// The configuration GUID has no Record.
    MissingRecord,
    /// The sole Record has an unexpected type.
    WrongRecordType,
    /// Unique owner, container and harvestable multi-config Record.
    Resolved {
        /// Physical DataForge Record index.
        record_index: u32,
    },
}

/// Reads harvestable placements in one physical SOCPAK without traversing its children.
///
/// # Errors
/// Returns selection, Archive, DataForge, XML or cancellation errors.
pub fn read_harvest_placements(
    archive: &Archive,
    entry_index: usize,
    cancel: Option<&CancelToken>,
) -> Result<HarvestPlacements, AssetReadError> {
    CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), cancel)?
        .read_harvest_placements(entry_index, cancel)
}

impl CatalogQuerySession<'_> {
    /// Reads harvestable placements in one selected SOCPAK.
    ///
    /// # Errors
    /// Returns the same errors as the standalone reader.
    pub fn read_harvest_placements(
        &self,
        entry_index: usize,
        cancel: Option<&CancelToken>,
    ) -> Result<HarvestPlacements, AssetReadError> {
        self.parsed(cancel)?
            .read_harvest_placements(entry_index, cancel)
    }
}

impl ParsedCatalogQueries<'_> {
    /// Reuses the parsed DataForge for a container-local harvestable placement join.
    ///
    /// # Errors
    /// Returns the same errors as the standalone reader.
    pub fn read_harvest_placements(
        &self,
        entry_index: usize,
        cancel: Option<&CancelToken>,
    ) -> Result<HarvestPlacements, AssetReadError> {
        self.project_fallible(cancel, |archive, source, forge| {
            read::placements(
                archive,
                entry_index,
                source.entry().origin().encryption(),
                forge,
                cancel,
            )
        })
    }
}

impl ValuesOnly<'_, '_> {
    /// Joins harvestable children to their physical containers, entities and Records.
    ///
    /// # Errors
    /// Returns selection, Archive, DataForge, XML or cancellation errors.
    pub fn read_harvest_placements(
        &self,
        entry_index: usize,
        cancel: Option<&CancelToken>,
    ) -> Result<HarvestPlacementValues, AssetReadError> {
        self.parsed.project_fallible(cancel, |archive, _, forge| {
            let result = read::placements(
                archive,
                entry_index,
                EvidenceStatus::Unassessed,
                forge,
                cancel,
            )?;
            Ok(HarvestPlacementValues {
                entry_index: result.entry_index,
                descriptor_index: result.descriptor_index,
                placements: result.placements,
                entities: result.entities,
                evidence: EvidenceStatus::Unassessed,
            })
        })
    }
}
