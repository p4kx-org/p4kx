// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Physical texture candidates for original particle parameters.

use p4kx_extraction::{self, PathIndexBuildError, TextureMemberCandidate, TextureMemberIndex};

use super::{ParticleLibrary, ParticleLibraryElement, SourcedXmlAttribute};

/// An original particle texture attribute and its owning Params node.
#[derive(Debug)]
#[non_exhaustive]
pub struct ParticleTexture<'a> {
    /// Physical node with its parent index.
    pub node: &'a ParticleLibraryElement,
    /// Attribute in source order with its original spelling and the query's evidence status.
    pub attribute: &'a SourcedXmlAttribute,
}

impl ParticleLibrary {
    /// Visits each `Texture` and `NormalTexture` on a `Params` node in source order.
    pub fn texture_references(&self) -> impl Iterator<Item = ParticleTexture<'_>> {
        self.nodes()
            .iter()
            .filter(|node| node.name().value().map(String::as_str) == Some("Params"))
            .flat_map(|node| {
                node.attributes()
                    .iter()
                    .filter(|attribute| {
                        matches!(
                            attribute.name.value().map(String::as_str),
                            Some("Texture" | "NormalTexture")
                        )
                    })
                    .map(move |attribute| ParticleTexture { node, attribute })
            })
    }
}

impl ParticleTexture<'_> {
    /// Returns the canonical root DDS path when the attribute names a supported path.
    #[must_use]
    pub fn header_path(&self) -> Option<String> {
        p4kx_extraction::texture_path(self.attribute.value.value()?)
            .map(|path| format!("Data/{path}"))
    }

    /// Lists every physical candidate in the supplied index without opening media.
    ///
    /// An unsupported selector returns None. An unmatched path returns an empty list.
    ///
    /// # Errors
    /// Returns an index or caller checkpoint failure.
    pub fn candidates_with<'a, E>(
        &self,
        index: &TextureMemberIndex<'a>,
        check: impl FnMut(u64) -> Result<(), E>,
    ) -> Result<Option<Vec<TextureMemberCandidate<'a>>>, PathIndexBuildError<E>> {
        let Some(path) = self.header_path() else {
            return Ok(None);
        };
        let matches = index
            .family_candidates_with(&path, check)?
            .collect::<Result<_, _>>()?;
        Ok(Some(matches))
    }
}
