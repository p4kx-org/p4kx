// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_chunks::{ByteOrder, Chunk, ChunkError, ChunkFile, Container};
use p4kx_cryxml::{
    SourceAttribute, SourceDocument, SourceElement, SourceReadError, SourceReadOptions,
};
use thiserror::Error;

use crate::Transform;
use crate::included_objects_chunk::{self, IncludedObjectsChunk};
use crate::soc_area_component::SocAreaComponent;
use crate::soc_entities::{self, ENTITIES};
use crate::soc_entity_component::SocEntityComponent;
use crate::soc_entity_links::SocEntityLinks;
use crate::soc_light_source::{SocLightGroupSource, SocLightSource};
use crate::soc_navigation_volume::SocNavigationVolume;
use crate::soc_source_node::{self, SocSourceNode, SocSourceValue};
use crate::soc_tile_port::SocTileAttachment;

/// A failure to open or interpret an authored SOC entity chunk.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum SocEntitySourceError {
    /// The chunk table is invalid.
    #[error("cannot read the SOC chunk table")]
    Chunks(#[from] ChunkError),
    /// The source uses a chunk framing other than `CrCh`.
    #[error("SOC entity sources require a CrCh chunk table")]
    Container,
    /// The entity chunk uses big-endian framing.
    #[error("SOC entity chunk {chunk_index} is big-endian")]
    BigEndian {
        /// Original chunk table index.
        chunk_index: usize,
    },
    /// The original chunk payload range cannot be read.
    #[error("SOC entity chunk {chunk_index} has no readable payload range")]
    ChunkRange {
        /// Original chunk table index.
        chunk_index: usize,
    },
    /// The original XML body cannot be read.
    #[error("cannot read the XML of SOC entity chunk {chunk_index}")]
    Xml {
        /// Original chunk table index.
        chunk_index: usize,
        /// Original XML decoding error.
        #[source]
        source: SourceReadError,
    },
    /// The XML body does not have the expected entity-list root.
    #[error("SOC entity chunk {chunk_index} has no Entities root")]
    Root {
        /// Original chunk table index.
        chunk_index: usize,
    },
}

/// The authored entity chunks of one SOC file.
#[derive(Debug)]
pub struct SocEntityFile<'input> {
    chunks: ChunkFile<&'input [u8]>,
}

impl<'input> SocEntityFile<'input> {
    /// Opens the original chunk table.
    ///
    /// # Errors
    /// Returns an error when the `CrCh` chunk table is unavailable or unreadable.
    pub fn parse(bytes: &'input [u8]) -> Result<Self, SocEntitySourceError> {
        let chunks = ChunkFile::parse(bytes)?;
        if chunks.container() != Container::CrCh {
            return Err(SocEntitySourceError::Container);
        }
        Ok(Self { chunks })
    }

    /// Reads entity chunks in physical table order, reporting failures at their original index.
    pub fn entity_chunks(
        &self,
    ) -> impl Iterator<Item = Result<SocEntityChunk<'_>, SocEntitySourceError>> {
        self.chunks
            .chunks_of(ENTITIES)
            .map(|(index, header)| self.read_chunk(index, header))
    }

    /// Borrows payloads outside the entity chunk kind in physical table order.
    pub fn non_entity_chunk_payloads(&self) -> impl Iterator<Item = &[u8]> {
        self.chunks
            .chunks()
            .iter()
            .enumerate()
            .filter(|(_, chunk)| chunk.chunk_type() != ENTITIES)
            .filter_map(|(index, _)| self.chunks.chunk_data(index))
    }

    /// Visits binary `IncludedObjects` chunks in physical table order.
    pub fn included_objects_chunks(&self) -> impl Iterator<Item = IncludedObjectsChunk<'_>> {
        included_objects_chunk::chunks(&self.chunks)
    }

    fn read_chunk<'file>(
        &'file self,
        chunk_index: usize,
        header: &'file Chunk,
    ) -> Result<SocEntityChunk<'file>, SocEntitySourceError> {
        if header.byte_order() == ByteOrder::Big {
            return Err(SocEntitySourceError::BigEndian { chunk_index });
        }
        let bytes = self
            .chunks
            .chunk_data(chunk_index)
            .ok_or(SocEntitySourceError::ChunkRange { chunk_index })?;
        let document =
            SourceDocument::parse(bytes, SourceReadOptions::default()).map_err(|source| {
                SocEntitySourceError::Xml {
                    chunk_index,
                    source,
                }
            })?;
        if !document.root().name().eq_ignore_ascii_case("Entities") {
            return Err(SocEntitySourceError::Root { chunk_index });
        }
        Ok(SocEntityChunk {
            chunk_index,
            header,
            document,
        })
    }
}

/// An entity chunk and its original XML body.
#[derive(Debug)]
pub struct SocEntityChunk<'file> {
    chunk_index: usize,
    header: &'file Chunk,
    document: SourceDocument<'file>,
}

impl SocEntityChunk<'_> {
    /// Returns the zero-based index in the original chunk table.
    #[must_use]
    pub const fn chunk_index(&self) -> usize {
        self.chunk_index
    }

    /// Returns the original chunk header, including its payload offset in the SOC.
    #[must_use]
    pub const fn header(&self) -> &Chunk {
        self.header
    }

    /// Borrows the XML body whose source coordinates are relative to the chunk payload.
    #[must_use]
    pub const fn document(&self) -> &SourceDocument<'_> {
        &self.document
    }

    /// Visits every direct Entity in its original element slot.
    pub fn entities(&self) -> impl Iterator<Item = SocEntity<'_>> {
        self.document
            .root()
            .elements()
            .enumerate()
            .filter_map(|(ordinal, element)| {
                element
                    .name()
                    .eq_ignore_ascii_case("Entity")
                    .then_some(SocEntity { ordinal, element })
            })
    }
}

/// An original Entity element with its physical position in the owning XML body.
#[derive(Debug, Clone, Copy)]
pub struct SocEntity<'document> {
    ordinal: usize,
    element: SourceElement<'document>,
}

impl<'document> SocEntity<'document> {
    const fn node(self) -> SocSourceNode<'document> {
        SocSourceNode::new(self.ordinal, self.element)
    }

    /// Returns the element's zero-based slot among the root's direct elements.
    #[must_use]
    pub const fn ordinal(self) -> usize {
        self.ordinal
    }

    /// Returns the original element and its attribute coordinates.
    #[must_use]
    pub const fn element(self) -> SourceElement<'document> {
        self.element
    }

    /// Returns original instance `EntityCryGUID` attributes in order.
    pub fn guid_attributes(self) -> impl Iterator<Item = SourceAttribute<'document>> {
        self.node().attributes("EntityCryGUID")
    }

    /// Returns original class `EntityClassGUID` attributes in order.
    pub fn class_guid_attributes(self) -> impl Iterator<Item = SourceAttribute<'document>> {
        self.node().attributes("EntityClassGUID")
    }

    /// Returns original class `EntityClass` attributes in order.
    pub fn class_name_attributes(self) -> impl Iterator<Item = SourceAttribute<'document>> {
        self.node().attributes("EntityClass")
    }

    /// Reads the finite authored `Radius`, including zero.
    #[must_use]
    pub fn radius(self) -> SocSourceValue<f64> {
        self.node().read("Radius", soc_source_node::finite)
    }

    /// Reads the nonblank `AttachmentType` with its original spelling.
    #[must_use]
    pub fn attachment_type(self) -> SocSourceValue<&'document str> {
        self.node()
            .read("AttachmentType", soc_source_node::nonblank)
    }

    /// Reads the nonblank `AttachmentTarget` without resolving a parent or bone.
    #[must_use]
    pub fn attachment_target(self) -> SocSourceValue<&'document str> {
        self.node()
            .read("AttachmentTarget", soc_source_node::nonblank)
    }

    /// Reads the three finite `ParentOffsetPos` components in source order.
    #[must_use]
    pub fn parent_offset_position(self) -> SocSourceValue<[f64; 3]> {
        self.node().read("ParentOffsetPos", soc_source_node::vector)
    }

    /// Reads the four finite `ParentOffsetRot` components in source order without normalization.
    #[must_use]
    pub fn parent_offset_rotation(self) -> SocSourceValue<[f64; 4]> {
        self.node().read("ParentOffsetRot", soc_source_node::vector)
    }

    /// Reads the finite scalar `ParentOffsetScale`.
    #[must_use]
    pub fn parent_offset_scale(self) -> SocSourceValue<f64> {
        self.node()
            .read("ParentOffsetScale", soc_source_node::finite)
    }

    /// Visits original `EntityLinks` groups.
    pub fn entity_links(self) -> impl Iterator<Item = SocEntityLinks<'document>> {
        SocEntityLinks::read(self.element)
    }

    /// Visits authored entity components with their original scopes and positions.
    pub fn authored_components(self) -> impl Iterator<Item = SocEntityComponent<'document>> {
        SocEntityComponent::read(self.element)
    }

    /// Visits original single-light components, regardless of the owner's class.
    pub fn authored_lights(self) -> impl Iterator<Item = SocLightSource<'document>> {
        SocLightSource::read(self.element)
    }

    /// Visits original light groups in either authored Entity scope.
    pub fn authored_light_groups(self) -> impl Iterator<Item = SocLightGroupSource<'document>> {
        SocLightGroupSource::read(self.element)
    }

    /// Visits original tile attachment declarations in Entity order.
    pub fn tile_attachments(self) -> impl Iterator<Item = SocTileAttachment<'document>> {
        SocTileAttachment::read(self.element)
    }

    /// Visits direct navigation volumes in their original Entity slots.
    pub fn navigation_volumes(self) -> impl Iterator<Item = SocNavigationVolume<'document>> {
        SocNavigationVolume::read(self.element)
    }

    /// Visits `AreaComponent` occurrences in their original Entity slots.
    pub fn area_components(self) -> impl Iterator<Item = SocAreaComponent<'document>> {
        SocAreaComponent::read(self.element)
    }

    /// Derives the container-local transform from unique `Pos`, `Rotate` and `Scale` attributes.
    #[must_use]
    pub fn local_transform(self) -> Option<Transform> {
        let mut position = None;
        let mut rotation = None;
        let mut scale = None;
        for attribute in self
            .element
            .attributes()
            .filter(|attribute| attribute.namespace().is_none())
        {
            let destination = match attribute.name() {
                "Pos" => &mut position,
                "Rotate" => &mut rotation,
                "Scale" => &mut scale,
                _ => continue,
            };
            if destination.replace(attribute.value()).is_some() {
                return None;
            }
        }
        soc_entities::transform_fields(position, rotation, scale)
    }
}
