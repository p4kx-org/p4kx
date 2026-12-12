// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::{self, Write};

use gltf_json as json;

use crate::instance::Instance;
use crate::layout::Layout;
use crate::mesh_vertex_map::{self, ObserveMesh};
use crate::scene::{Scene, write_scene};
use crate::texture_loader::{NoTextures, TextureLoader};
use crate::{GlbOptions, GlbSummary, GltfError, MeshVertexMap};

/// Fields actually emitted for one original scene wrapper.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct EmittedSceneWrapper<'a> {
    /// The zero-based GLB node index of the original scene wrapper.
    pub node: usize,
    /// Whether this node has an emitted name.
    pub has_name: bool,
    /// Whether this node has an emitted translation.
    pub has_translation: bool,
    /// Whether this node has an emitted rotation.
    pub has_rotation: bool,
    children: &'a [json::Index<json::Node>],
}

impl EmittedSceneWrapper<'_> {
    /// Returns actual child node indices in the order written to this wrapper.
    pub fn children(&self) -> impl ExactSizeIterator<Item = usize> + '_ {
        self.children.iter().map(json::Index::value)
    }
}

/// One observed mesh or original scene wrapper in the emitted GLB.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub enum SceneGlbObservation<'a> {
    /// One actual mesh and its emitted primitive map.
    Mesh(MeshVertexMap<'a>),
    /// One original scene wrapper and its actual emitted fields.
    Wrapper(EmittedSceneWrapper<'a>),
}

/// Writes a scene and visits its original wrappers and emitted meshes.
///
/// # Errors
/// Returns scene, write, or observer failures.
pub fn write_scene_glb_observing_wrappers(
    scene: &Scene<'_>,
    options: &GlbOptions,
    textures: Option<&dyn TextureLoader>,
    out: &mut impl Write,
    visitor: &mut impl FnMut(SceneGlbObservation<'_>) -> io::Result<()>,
) -> Result<GlbSummary, GltfError> {
    write_scene(
        scene,
        options,
        textures.unwrap_or(&NoTextures),
        out,
        Some(OutputVisitor::Scene {
            original_wrappers: scene.nodes().len(),
            visitor,
        }),
    )
}

type ObserveScene<'callback> = dyn FnMut(SceneGlbObservation<'_>) -> io::Result<()> + 'callback;

pub(crate) enum OutputVisitor<'call, 'callback> {
    Mesh(&'call mut ObserveMesh<'callback>),
    Scene {
        original_wrappers: usize,
        visitor: &'call mut ObserveScene<'callback>,
    },
}

impl OutputVisitor<'_, '_> {
    pub(crate) fn observe(
        self,
        root: &json::Root,
        layout: &Layout<'_>,
        instances: &[Instance<'_>],
        lod: u32,
    ) -> io::Result<()> {
        match self {
            Self::Mesh(visitor) => mesh_vertex_map::observe(root, layout, instances, lod, visitor),
            Self::Scene {
                original_wrappers,
                visitor,
            } => {
                let wrappers = root
                    .nodes
                    .get(..original_wrappers)
                    .ok_or_else(|| io::Error::other("the GLB omitted an original scene wrapper"))?;
                for (index, wrapper) in wrappers.iter().enumerate() {
                    visitor(SceneGlbObservation::Wrapper(EmittedSceneWrapper {
                        node: index,
                        has_name: wrapper.name.is_some(),
                        has_translation: wrapper.translation.is_some(),
                        has_rotation: wrapper.rotation.is_some(),
                        children: wrapper.children.as_deref().unwrap_or_default(),
                    }))?;
                }
                mesh_vertex_map::observe(root, layout, instances, lod, &mut |mesh| {
                    visitor(SceneGlbObservation::Mesh(mesh))
                })
            }
        }
    }
}
