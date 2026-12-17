// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io;

use p4kx_extraction::{ArchiveDefaultMaterial, GlbMeshOrigins, ModelArchiveSource};
use p4kx_gltf::{
    GlbOptions, GlbSummary, GltfError, MeshVertexMap, Scene, SceneNode, ScenePart, TextureLoader,
    write_scene_glb_observed,
};
use p4kx_model::{MaterialStatus, Model};

use crate::paint_provenance::glb_paint_extras;
use crate::{Assembly, CreatureAnimations, PaintAppearanceValues, Part, creature_rig};

impl Part {
    /// Returns whether this attachment consists only of unassigned `TempBox` proxies.
    #[must_use]
    pub fn is_placeholder_box(&self) -> bool {
        const BOX_TRIANGLES: usize = 6 * 2;
        let Some(model) = self.model() else {
            return false;
        };
        self.parent().is_some()
            && matches!(self.materials(), MaterialStatus::Unnamed)
            && !model.lods.is_empty()
            && model.lods.iter().all(|lod| {
                lod.triangle_count() == BOX_TRIANGLES
                    && lod.meshes.iter().all(|mesh| {
                        model
                            .nodes
                            .get(mesh.node)
                            .is_some_and(|node| node.name.eq_ignore_ascii_case("TempBox"))
                    })
            })
    }
}

impl Assembly {
    pub(crate) fn scene(&self) -> Result<Scene<'_>, GltfError> {
        self.scene_with(|_, _| {})
    }

    /// Writes an Assembly GLB and visits emitted meshes with their original part or attachment sources.
    ///
    /// # Errors
    /// Returns scene and write failures, or an error from the visitor.
    pub fn write_glb_with_vertex_origins(
        &self,
        options: &GlbOptions,
        textures: &dyn TextureLoader,
        out: &mut impl io::Write,
        visitor: &mut impl FnMut(MeshVertexMap<'_>, &Model, &[ModelArchiveSource]) -> io::Result<()>,
    ) -> Result<GlbSummary, GltfError> {
        self.write_glb_animated_with_vertex_origins(
            &CreatureAnimations::default(),
            options,
            textures,
            out,
            visitor,
        )
    }

    /// Writes a GLB with fitted animations and the original sources of emitted meshes.
    ///
    /// # Errors
    /// Returns scene and write failures, or an error from the visitor.
    pub fn write_glb_animated_with_vertex_origins(
        &self,
        animations: &CreatureAnimations<'_>,
        options: &GlbOptions,
        textures: &dyn TextureLoader,
        out: &mut impl io::Write,
        visitor: &mut impl FnMut(MeshVertexMap<'_>, &Model, &[ModelArchiveSource]) -> io::Result<()>,
    ) -> Result<GlbSummary, GltfError> {
        self.write_glb_animated_observed(
            animations,
            options,
            textures,
            out,
            None,
            &mut |mesh, part, sources| visitor(mesh, part.model, sources),
        )
    }

    /// Writes the Assembly with its fitted paint and captures emitted mesh origins.
    ///
    /// # Errors
    /// Returns scene, write, or source observation failures.
    pub fn write_glb_animated_with_mesh_origins(
        &self,
        animations: &CreatureAnimations<'_>,
        options: &GlbOptions,
        textures: &dyn TextureLoader,
        out: &mut impl io::Write,
        paint: Option<&PaintAppearanceValues>,
        origins: &mut GlbMeshOrigins,
    ) -> Result<GlbSummary, GltfError> {
        let extras = paint.map(glb_paint_extras);
        self.write_glb_animated_observed(
            animations,
            options,
            textures,
            out,
            extras.as_ref(),
            &mut |mesh, part, sources| {
                origins.observe_mesh_with_primitives(mesh, part.materials, sources)
            },
        )
    }

    fn write_glb_animated_observed(
        &self,
        animations: &CreatureAnimations<'_>,
        options: &GlbOptions,
        textures: &dyn TextureLoader,
        out: &mut impl io::Write,
        extras: Option<&serde_json::Value>,
        visitor: &mut impl FnMut(
            MeshVertexMap<'_>,
            &ScenePart<'_>,
            &[ModelArchiveSource],
        ) -> io::Result<()>,
    ) -> Result<GlbSummary, GltfError> {
        let mut sources: Vec<&[ModelArchiveSource]> = Vec::new();
        let scene = self
            .scene_with(|node, origin| {
                sources.resize(node + 1, &[]);
                if let Some(slot) = sources.get_mut(node) {
                    *slot = origin;
                }
            })?
            .with_animations(animations.animations().iter().copied());
        let scene = if let Some(extras) = extras {
            scene.with_asset_extras(extras)
        } else {
            scene
        };
        write_scene_observed(&scene, &sources, options, Some(textures), out, visitor)
    }

    fn scene_with<'a>(
        &'a self,
        mut observe: impl FnMut(usize, &'a [ModelArchiveSource]),
    ) -> Result<Scene<'a>, GltfError> {
        let mut scene = creature_rig::skeleton_of(&self.parts, &self.issues, self.lod)
            .map_or_else(Scene::new, |skeleton| Scene::new().with_skeleton(skeleton));
        let fallback = self
            .default_material
            .as_deref()
            .and_then(ArchiveDefaultMaterial::material);
        for part in &self.parts {
            let mut node = SceneNode::new(part.name.clone(), part.parent, part.local);
            if let Some(model) = &part.model {
                let drawn = ScenePart::new(model, part.materials())
                    .with_placeholder_box(part.is_placeholder_box());
                let drawn = fallback.map_or(drawn, |material| drawn.with_fallback(material));
                node = node.with_part(
                    part.palette()
                        .map_or(drawn, |palette| drawn.with_palette(palette)),
                );
            }
            let index = scene.push(node)?;
            observe(index, part.model_archive_sources());
        }
        for (index, attached) in self.attached_models() {
            let drawn = ScenePart::new(&attached.model, attached.materials());
            let drawn = fallback.map_or(drawn, |material| drawn.with_fallback(material));
            let palette = self.parts.get(index).and_then(Part::palette);
            let node = SceneNode::new(attached.name.clone(), Some(index), attached.local)
                .with_part(palette.map_or(drawn, |palette| drawn.with_palette(palette)));
            let index = scene.push(node)?;
            observe(index, attached.model_archive_sources());
        }
        if let Some(interior) = &self.interior {
            interior.add_to_scene(&mut scene, self.parts.len(), &mut observe)?;
        }
        Ok(scene)
    }
}

pub(crate) fn write_scene_observed(
    scene: &Scene<'_>,
    sources: &[&[ModelArchiveSource]],
    options: &GlbOptions,
    textures: Option<&dyn TextureLoader>,
    out: &mut impl io::Write,
    visitor: &mut impl FnMut(MeshVertexMap<'_>, &ScenePart<'_>, &[ModelArchiveSource]) -> io::Result<()>,
) -> Result<GlbSummary, GltfError> {
    write_scene_glb_observed(scene, options, textures, out, &mut |map| {
        let (part, sources) = observed_mesh_owner(scene, sources, map.scene_node)?;
        visitor(map, part, sources)
    })
}

pub(crate) fn observed_mesh_owner<'view, 'source>(
    scene: &'view Scene<'source>,
    sources: &[&'source [ModelArchiveSource]],
    scene_node: Option<usize>,
) -> io::Result<(&'view ScenePart<'source>, &'source [ModelArchiveSource])> {
    let owned = scene_node.and_then(|node| {
        let part = scene.nodes().get(node)?.part.as_ref()?;
        Some((part, *sources.get(node)?))
    });
    owned.ok_or_else(|| io::Error::other("scene mesh lost its producer node"))
}
