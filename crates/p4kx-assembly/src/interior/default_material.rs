// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::{self, Write};
use std::sync::Arc;

use p4kx_extraction::{ArchiveDefaultMaterial, GlbMeshOrigins, ModelArchiveSource};
use p4kx_gltf::{
    GlbOptions, GlbSummary, GltfError, MaterialMode, MeshVertexMap, Scene, SceneGlbObservation,
    SceneNode, ScenePart, TextureLoader, write_scene_glb, write_scene_glb_observing_wrappers,
    write_scene_glb_with,
};
use p4kx_model::{MaterialStatus, Model, Transform};

use super::container_origins;
use super::{Interior, InteriorPart};
use crate::ModelProvider;
use crate::assembly::scene;

fn parts_models(parts: &[InteriorPart]) -> impl Iterator<Item = (&Model, &MaterialStatus)> {
    parts
        .iter()
        .filter_map(|part| Some((part.model()?, part.materials())))
}

pub(super) fn resolve(
    parts: &[InteriorPart],
    provider: &dyn ModelProvider,
) -> Option<Arc<ArchiveDefaultMaterial>> {
    let requires_fallback = parts_models(parts).any(|(model, materials)| {
        model
            .lods
            .iter()
            .any(|lod| lod.requires_material_fallback(materials))
    });
    if requires_fallback {
        provider.default_material()
    } else {
        None
    }
}

impl Interior {
    /// Returns the original fallback decision for the Interior's drawn models at this LOD.
    #[must_use]
    pub fn default_material(&self, level: u32) -> Option<&ArchiveDefaultMaterial> {
        self.default_material.as_deref().filter(|_| {
            parts_models(&self.parts).any(|(model, materials)| {
                model
                    .nearest_lod(level)
                    .is_some_and(|lod| lod.requires_material_fallback(materials))
            })
        })
    }

    /// Adds the parts to `scene`, the root container below the node `parent` placed by
    /// `placement`, every other part below its own parent; returns the index of the root's node,
    /// or `None` when the Interior has no parts and nothing was added.
    ///
    /// # Errors
    ///
    /// Returns [`GltfError::InvalidSceneNode`] when `parent` is not a node of `scene`.
    pub fn add_to_scene<'s>(
        &'s self,
        scene: &mut Scene<'s>,
        parent: Option<usize>,
        placement: Transform,
    ) -> Result<Option<usize>, GltfError> {
        self.add_to_scene_observing_models(scene, parent, placement, &mut |_, _| {})
    }

    pub(crate) fn add_to_scene_observing_models<'s>(
        &'s self,
        scene: &mut Scene<'s>,
        parent: Option<usize>,
        placement: Transform,
        observe: &mut impl FnMut(usize, &'s [ModelArchiveSource]),
    ) -> Result<Option<usize>, GltfError> {
        let mut nodes = Vec::with_capacity(self.parts.len());
        let fallback = self
            .default_material
            .as_deref()
            .and_then(ArchiveDefaultMaterial::material);
        for part in &self.parts {
            let (above, local) = part.parent.map_or((parent, placement), |index| {
                (nodes.get(index).copied(), part.local)
            });
            let mut node = SceneNode::new(part.name.clone(), above, local);
            if let Some(model) = &part.model {
                let scene_part = ScenePart::new(model, part.materials());
                let mut scene_part =
                    fallback.map_or(scene_part, |material| scene_part.with_fallback(material));
                if let Some(palette) = part.palette() {
                    scene_part = scene_part.with_palette(palette);
                }
                node = node.with_part(scene_part);
            }
            if let Some(light) = part.scene_light() {
                node = node.with_light(light);
            }
            let index = scene.push(node)?;
            observe(index, part.model_archive_sources());
            nodes.push(index);
        }
        Ok(nodes.first().copied())
    }

    /// Writes the Interior as a GLB file to `out`: a node per part below the node of its parent,
    /// placed by its transform, with the nodes of its model below it; `out` should be buffered.
    /// `options.lod` should be the level the Interior was built at.
    ///
    /// # Errors
    ///
    /// Returns [`GltfError::TooLarge`] when the Interior does not fit in a GLB file and
    /// [`GltfError::Write`] when `out` fails.
    pub fn write_glb(
        &self,
        options: &GlbOptions,
        out: &mut impl Write,
    ) -> Result<GlbSummary, GltfError> {
        let mut scene = Scene::new();
        self.add_to_scene(&mut scene, None, Transform::IDENTITY)?;
        write_scene_glb(&scene, options, out)
    }

    /// Writes the Interior as a GLB file to `out` like [`Self::write_glb`], taking the textures
    /// of [`MaterialMode::Textures`](p4kx_gltf::MaterialMode::Textures) from `textures`; a texture
    /// that cannot be loaded leaves the material's plain colour and is listed in
    /// [`GlbSummary::texture_fallbacks`].
    ///
    /// # Errors
    ///
    /// As [`Self::write_glb`].
    pub fn write_glb_with(
        &self,
        options: &GlbOptions,
        textures: &dyn TextureLoader,
        out: &mut impl Write,
    ) -> Result<GlbSummary, GltfError> {
        let mut scene = Scene::new();
        self.add_to_scene(&mut scene, None, Transform::IDENTITY)?;
        write_scene_glb_with(&scene, options, textures, out)
    }

    /// Writes the Interior GLB and visits emitted meshes with their producing model sources.
    ///
    /// # Errors
    /// Returns scene and write failures, or an error from the visitor.
    pub fn write_glb_with_vertex_origins(
        &self,
        options: &GlbOptions,
        textures: &dyn TextureLoader,
        out: &mut impl Write,
        visitor: &mut impl FnMut(MeshVertexMap<'_>, &Model, &[ModelArchiveSource]) -> io::Result<()>,
    ) -> Result<GlbSummary, GltfError> {
        self.write_glb_observed(options, textures, out, &mut |mesh, part, sources| {
            visitor(mesh, part.model, sources)
        })
    }

    /// Writes the Interior GLB and retains original primitive and observed container inputs.
    ///
    /// # Errors
    /// Returns scene, write, or source observation failures.
    pub fn write_glb_with_mesh_origins(
        &self,
        options: &GlbOptions,
        textures: &dyn TextureLoader,
        out: &mut impl Write,
        origins: &mut GlbMeshOrigins,
    ) -> Result<GlbSummary, GltfError> {
        self.write_glb_recording_origins(options, Some(textures), out, origins)
    }

    /// Writes a colour-only GLB with the original primitive and observed container inputs.
    ///
    /// # Errors
    /// Returns scene, write, or source observation failures.
    pub fn write_glb_colours_with_mesh_origins(
        &self,
        options: &GlbOptions,
        out: &mut impl Write,
        origins: &mut GlbMeshOrigins,
    ) -> Result<GlbSummary, GltfError> {
        let colours = options.with_materials(MaterialMode::Colours);
        self.write_glb_recording_origins(&colours, None, out, origins)
    }

    fn write_glb_recording_origins(
        &self,
        options: &GlbOptions,
        textures: Option<&dyn TextureLoader>,
        out: &mut impl Write,
        origins: &mut GlbMeshOrigins,
    ) -> Result<GlbSummary, GltfError> {
        let prepared = self.scene_with_model_sources()?;
        if self.container_sources.is_empty() {
            return scene::write_scene_observed(
                &prepared.scene,
                &prepared.sources,
                options,
                textures,
                out,
                &mut |mesh, part, sources| {
                    origins.observe_mesh_with_primitives(mesh, part.materials, sources)
                },
            );
        }
        write_scene_glb_observing_wrappers(
            &prepared.scene,
            options,
            textures,
            out,
            &mut |observed| match observed {
                SceneGlbObservation::Mesh(mesh) => {
                    let (part, sources) = scene::observed_mesh_owner(
                        &prepared.scene,
                        &prepared.sources,
                        mesh.scene_node,
                    )?;
                    origins.observe_mesh_with_primitives(mesh, part.materials, sources)
                }
                SceneGlbObservation::Wrapper(wrapper) => {
                    container_origins::write_wrapper(&self.container_sources, wrapper, origins)
                }
                _ => Ok(()),
            },
        )
    }

    fn write_glb_observed(
        &self,
        options: &GlbOptions,
        textures: &dyn TextureLoader,
        out: &mut impl Write,
        visitor: &mut impl FnMut(
            MeshVertexMap<'_>,
            &ScenePart<'_>,
            &[ModelArchiveSource],
        ) -> io::Result<()>,
    ) -> Result<GlbSummary, GltfError> {
        let prepared = self.scene_with_model_sources()?;
        scene::write_scene_observed(
            &prepared.scene,
            &prepared.sources,
            options,
            Some(textures),
            out,
            visitor,
        )
    }

    fn scene_with_model_sources(&self) -> Result<SceneWithSources<'_>, GltfError> {
        let mut scene = Scene::new();
        let mut sources = Vec::with_capacity(self.parts.len());
        self.add_to_scene_observing_models(
            &mut scene,
            None,
            Transform::IDENTITY,
            &mut |_, origin| {
                sources.push(origin);
            },
        )?;
        Ok(SceneWithSources { scene, sources })
    }
}

struct SceneWithSources<'a> {
    scene: Scene<'a>,
    sources: Vec<&'a [ModelArchiveSource]>,
}
