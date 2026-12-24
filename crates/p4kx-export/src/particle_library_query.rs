// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selective access to original particle libraries.

use p4kx_extraction::{Archive, CancelToken};

use super::ArchiveValuesOnly;
use super::loose_definitions::{DefinitionRead, LooseDefinitionSnapshot, LooseDefinitionValues};
use crate::build_derived::particle_library;
pub use crate::build_derived::particle_library::{ParticleLibrary, ParticleLibraryElement};
use crate::catalog_read::loose_definition::Selection;
pub use crate::catalog_read::original::{PhysicalEntryIdentity, SourcedXmlAttribute};
use crate::{CatalogError, Kind};

#[path = "particle_texture_query.rs"]
mod textures;
pub use textures::ParticleTexture;

/// Selects original particle libraries in the opened root Archive.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum ParticleLibrarySelection {
    /// Every admitted particle-library Entry in directory order.
    All,
    /// The Entry at this original root directory index.
    EntryIndex(u32),
}

/// Selected original particle libraries with scoped read and source evidence.
pub type ParticleLibrarySnapshot = LooseDefinitionSnapshot<ParticleLibrary>;

const LIBRARIES: DefinitionRead<ParticleLibrary> = DefinitionRead::Entries(
    Kind::ParticleLibraries,
    |archive, capture, ledger, options, selection| {
        particle_library::read_selected(
            archive,
            selection.entries(archive),
            capture,
            ledger,
            options.filter,
            options.cancel,
        )
    },
);

impl ParticleLibrarySelection {
    const fn entries(self) -> Selection<'static> {
        match self {
            Self::All => Selection::All,
            Self::EntryIndex(index) => Selection::EntryIndex(index),
        }
    }
}

/// Reads selected particle libraries and their typed original XML fields.
///
/// Entry indices are local to the opened Archive. Read and parse failures are
/// counted in the snapshot. Each sourced value carries its encryption marker.
/// The query opens no DataForge or referenced media.
///
/// # Errors
/// Returns an Archive-change, source-accounting or cancellation error.
pub fn read_particle_libraries(
    archive: &Archive,
    selection: ParticleLibrarySelection,
    cancel: Option<&CancelToken>,
) -> Result<ParticleLibrarySnapshot, CatalogError> {
    LIBRARIES.read(archive, selection.entries(), cancel)
}

impl ArchiveValuesOnly<'_> {
    /// Reads particle libraries in XML order without assessing field origins or coverage.
    ///
    /// # Errors
    /// Returns Archive-change, source-accounting or cancellation errors.
    pub fn read_particle_libraries(
        &self,
        selection: ParticleLibrarySelection,
        cancel: Option<&CancelToken>,
    ) -> Result<LooseDefinitionValues<ParticleLibrary>, CatalogError> {
        LIBRARIES.values(self.archive, selection.entries(), cancel)
    }
}
