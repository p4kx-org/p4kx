// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_cryxml::SourceElement;

use crate::soc_source_node::{self, SocSourceNode, SocSourceValue};

/// One direct `NavigationVolume` declaration, independent of the Entity's area components.
#[derive(Debug, Clone, Copy)]
pub struct SocNavigationVolume<'document> {
    node: SocSourceNode<'document>,
}

impl<'document> SocNavigationVolume<'document> {
    pub(crate) fn read(entity: SourceElement<'document>) -> impl Iterator<Item = Self> {
        SocSourceNode::children(entity, "NavigationVolume").map(|node| Self { node })
    }

    /// Returns the zero-based slot among the Entity's direct elements.
    #[must_use]
    pub const fn ordinal(self) -> usize {
        self.node.ordinal()
    }

    /// Borrows the original declaration, including unrecognized geometry and source addresses.
    #[must_use]
    pub const fn element(self) -> SourceElement<'document> {
        self.node.element()
    }

    /// Reads the declared format version.
    #[must_use]
    pub fn version(self) -> SocSourceValue<u32> {
        self.node.read("Version", |text| text.trim().parse().ok())
    }

    /// Reads the navigation exclusion flag.
    #[must_use]
    pub fn exclusion(self) -> SocSourceValue<bool> {
        self.node.read("Exclusion", soc_source_node::boolean)
    }

    /// Reads the authored height in local coordinates.
    #[must_use]
    pub fn height(self) -> SocSourceValue<f64> {
        self.node.read("Height", soc_source_node::finite)
    }

    /// Reads the declared lower bound without recomputing it from the outline.
    #[must_use]
    pub fn minimum(self) -> SocSourceValue<[f64; 3]> {
        self.node.read("MinAABB", soc_source_node::vector)
    }

    /// Reads the declared upper bound without recomputing it from the outline.
    #[must_use]
    pub fn maximum(self) -> SocSourceValue<[f64; 3]> {
        self.node.read("MaxAABB", soc_source_node::vector)
    }

    /// Visits each direct shape in source order, including empty shapes.
    pub fn shapes(self) -> impl Iterator<Item = SocNavigationShape<'document>> {
        SocSourceNode::children(self.element(), "Shape").map(|node| SocNavigationShape { node })
    }
}

/// One authored outline in a navigation volume.
#[derive(Debug, Clone, Copy)]
pub struct SocNavigationShape<'document> {
    node: SocSourceNode<'document>,
}

impl<'document> SocNavigationShape<'document> {
    /// Returns the zero-based slot among the volume's direct elements.
    #[must_use]
    pub const fn ordinal(self) -> usize {
        self.node.ordinal()
    }

    /// Borrows the original shape and its source address.
    #[must_use]
    pub const fn element(self) -> SourceElement<'document> {
        self.node.element()
    }

    /// Visits every declared vertex, including repeated and malformed positions.
    pub fn vertices(self) -> impl Iterator<Item = SocNavigationVertex<'document>> {
        SocSourceNode::children(self.element(), "Vertex").map(|node| SocNavigationVertex { node })
    }
}

/// One local vertex of a navigation shape.
#[derive(Debug, Clone, Copy)]
pub struct SocNavigationVertex<'document> {
    node: SocSourceNode<'document>,
}

impl<'document> SocNavigationVertex<'document> {
    /// Returns the zero-based slot among the shape's direct elements.
    #[must_use]
    pub const fn ordinal(self) -> usize {
        self.node.ordinal()
    }

    /// Borrows the original vertex and its source address.
    #[must_use]
    pub const fn element(self) -> SourceElement<'document> {
        self.node.element()
    }

    /// Reads the original position before any Entity or placement transform.
    #[must_use]
    pub fn position(self) -> SocSourceValue<[f64; 3]> {
        self.node.read("Pos", soc_source_node::vector)
    }
}
