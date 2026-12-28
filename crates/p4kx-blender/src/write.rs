// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;
use std::sync::atomic::AtomicBool;

use p4kx_assembly::{Assembly, Issue as AssemblyIssue, ModelProvider};
use p4kx_extraction::ArchiveDefaultMaterial;
use p4kx_gltf::{GlbOptions, TextureLoader};

use crate::build::{Inputs, manifest};
use crate::collect::Collected;
use crate::creature::write_creature_package;
use crate::entity_classification::EntityClassifications;
use crate::finite::sanitise;
use crate::items::{Item, entity_ref, items};
use crate::manifest::{
    BuildInfo, EntityRef, MESHES_FOLDER, Manifest, Replacement, TEXTURES_FOLDER,
};
use crate::package_receipt::{self, PackageFile};
use crate::package_scene_provenance::{self, SceneFields};
use crate::package_summary;
use crate::plan::MeshPlan;
use crate::stage::Staging;
use crate::textures::{self, WrittenTextures};
use crate::{PackageError, PackageResult, PackageSummary, PackageWriteContext, meshes};

/// What the package records about where the Assembly comes from and how it was chosen.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct PackageInfo {
    /// The Channel folder name of the Archive.
    pub channel: Option<String>,
    /// The Build of the Archive.
    pub build: Option<BuildInfo>,
    /// The ports the Loadout leaves out.
    pub exclude: Vec<String>,
    /// The Entities attached to a port instead of what it holds.
    pub replace: Vec<Replacement>,
}

impl PackageInfo {
    /// Creates the information for an Archive in the Channel `channel` with the Build `build`.
    #[must_use]
    pub const fn new(channel: Option<String>, build: Option<BuildInfo>) -> Self {
        Self {
            channel,
            build,
            exclude: Vec::new(),
            replace: Vec::new(),
        }
    }

    /// Records the Loadout changes the Assembly was built with.
    #[must_use]
    pub fn with_changes(mut self, exclude: Vec<String>, replace: Vec<Replacement>) -> Self {
        self.exclude = exclude;
        self.replace = replace;
        self
    }
}

/// Writes `assembly` as a package into the folder `out`.
///
/// The package is a folder with `scene.json`, one GLB file per distinct mesh below `meshes` and one
/// PNG file per distinct texture below `textures`; the module documentation of the crate and
/// `docs/blender-package.md` describe it. Meshes are drawn with plain colours, with the palette of
/// each part applied; the textures of their materials are written as they are in the Archive, at
/// the mip level `options.texture_mip`, not baked into the meshes. The material descriptions list
/// every texture slot, layer, palette entry and shader parameter of the materials the meshes are
/// drawn with; `models` supplies the layer materials their layers name. The level of detail, the mip
/// level and the vertex colours are those of `options`; `options.materials` is ignored. The
/// Interior of `assembly`, if it has one, is written below an `Interior` node of the root: its
/// containers, models, props and lights are nodes of the kinds `container`, `object` and `light`.
///
/// An Assembly of a creature with its skeleton and a skin bound to it ([`Assembly::creature_skins`]
/// yields a part) is written as one skinned rig mesh instead: `meshes/m0001.glb` holds the skeleton, the skins and the parts on
/// its bones, with their textures embedded, and the one node draws it with a `rig`; `models` is
/// not read then and `options.materials` is ignored as above. Its Interior is left out and listed as
/// the issue `interior_not_written`.
///
/// Everything is written into a temporary folder next to `out`, which replaces `out` once the
/// package is complete. `out` must not exist, or be an empty folder, or hold a package an earlier
/// run wrote; an earlier package stays when the new one fails. `cancelled` is polled between
/// files and during GLB output. Cancellation returns [`PackageError::Cancelled`].
///
/// A texture that cannot be loaded does not fail the package: its materials keep their plain
/// colours and the manifest lists it among the issues.
///
/// # Errors
///
/// Returns [`PackageError::Refused`] when `out` lies inside a Star Citizen installation,
/// [`PackageError::NotAPackage`] when `out` is something else than the above,
/// [`PackageError::Mesh`] when a mesh does not fit in a GLB file, [`PackageError::Write`] when a
/// file or folder cannot be written and [`PackageError::Cancelled`] when `cancelled` returned
/// true.
pub fn write_package(
    assembly: &Assembly,
    models: &dyn ModelProvider,
    textures: &dyn TextureLoader,
    options: &GlbOptions,
    info: &PackageInfo,
    out: &Path,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> PackageResult<PackageSummary> {
    let observed = AtomicBool::new(false);
    write_package_with_context(
        assembly,
        models,
        textures,
        options,
        info,
        out,
        &PackageWriteContext::standalone(cancelled, &observed),
    )
}

/// Writes an Assembly package with source protection at every output boundary.
///
/// # Errors
/// Returns protection, cancellation, package validation, mesh or file failures.
pub fn write_package_with_context(
    assembly: &Assembly,
    models: &dyn ModelProvider,
    textures: &dyn TextureLoader,
    options: &GlbOptions,
    info: &PackageInfo,
    out: &Path,
    context: &PackageWriteContext<'_>,
) -> PackageResult<PackageSummary> {
    if assembly
        .creature_skins()
        .is_some_and(|mut skins| skins.next().is_some())
    {
        if context.collision_source.is_some() {
            return Err(crate::collision_helper_model::error(std::io::Error::other(
                "collision helpers require a decomposed Assembly package",
            )));
        }

        return write_creature_package(assembly, textures, options, info, out, context);
    }
    let scene = Scene {
        entity: entity_ref(assembly.root()),
        items: items(assembly),
        issues: assembly.issues(),
        authored_soc: None,
        classification: Some(assembly),
    };
    write_scene(&scene, models, textures, options, info, out, context)
}

/// The nodes of a package before the files are written, and where they come from.
pub(crate) struct Scene<'a> {
    pub(crate) entity: EntityRef,
    pub(crate) items: Vec<Item<'a>>,
    pub(crate) issues: &'a [AssemblyIssue],
    pub(crate) authored_soc: Option<&'a crate::SocScene>,
    pub(crate) classification: Option<&'a Assembly>,
}

pub(crate) fn write_scene(
    scene: &Scene<'_>,
    models: &dyn ModelProvider,
    textures: &dyn TextureLoader,
    options: &GlbOptions,
    info: &PackageInfo,
    out: &Path,
    context: &PackageWriteContext<'_>,
) -> PackageResult<PackageSummary> {
    let staging = Staging::create(out, *context)?;
    let result = write_scene_files(
        scene,
        models,
        textures,
        options,
        info,
        staging.path(),
        context,
    );
    staging.complete(result)
}

fn write_scene_files(
    scene: &Scene<'_>,
    models: &dyn ModelProvider,
    textures: &dyn TextureLoader,
    options: &GlbOptions,
    info: &PackageInfo,
    staging: &Path,
    context: &PackageWriteContext<'_>,
) -> PackageResult<PackageSummary> {
    let items = &scene.items;
    let plan = MeshPlan::of(items);
    let fallback = crate::package_default_material::select(items, &plan, options.lod, models);
    let fallback = fallback.as_deref();
    let mut collected = Collected::of(items, &plan, options.lod, models, fallback, context)?;
    if context.shader_source.is_some() {
        crate::shader_graphs::request_tables(&mut collected, staging)?;
    }
    context.check()?;
    collected.resolve_normals(context.texture_source.map_or(textures, |source| source));
    let WrittenTextures {
        outcomes,
        viewport_tiles,
    } = textures::write_all(
        &collected.wanted,
        crate::import_cache::atlas::plan(items, &plan, &collected, fallback, options, context)?,
        textures,
        options.texture_mip,
        &staging.join(TEXTURES_FOLDER),
        context,
    )?;
    let written = meshes::write_all(
        items,
        &plan,
        options,
        &staging.join(MESHES_FOLDER),
        context,
        meshes::MeshMaterials::new(fallback, textures, &viewport_tiles),
    )?;
    drop(viewport_tiles);
    context.check()?;
    let mut authored_files = collected.library_sources.write_authored(staging, context)?;
    let inputs = Inputs {
        entity: scene.entity.clone(),
        assembly_issues: scene.issues,
        items,
        info,
        options,
        plan: &plan,
        collected: &collected,
        outcomes: &outcomes,
        meshes: &written,
    };
    let CompletedManifest {
        mut manifest,
        authored_soc,
        collision,
    } = complete_manifest(&inputs, scene, fallback, staging, context)?;
    let summary = package_summary::summarise(&manifest, &outcomes, &written);
    let mut files = package_receipt::scene_files(written, &outcomes, authored_soc);
    files.append(&mut authored_files);
    files.extend(collision);
    files.extend(crate::sky::extras(&mut manifest, staging, context)?);
    finish_scene(&manifest, staging, context, files, summary)
}

fn record_paint_provenance(
    manifest: &mut Manifest,
    assembly: Option<&Assembly>,
) -> PackageResult<()> {
    if let Some(assembly) = assembly
        && let Some(paint) = assembly
            .paint_provenance()
            .map_err(|error| PackageError::PaintEvidence(Box::new(error)))?
    {
        manifest.paint_provenance = Some(
            serde_json::to_value(paint)
                .map_err(|error| PackageError::PaintEvidence(Box::new(error)))?,
        );
        if manifest.version == crate::manifest::FORMAT_VERSION {
            crate::manifest::PAINT_FORMAT_VERSION.clone_into(&mut manifest.version);
        }
    }
    Ok(())
}

fn finish_scene(
    manifest: &Manifest,
    staging: &Path,
    context: &PackageWriteContext<'_>,
    files: Vec<PackageFile>,
    mut summary: PackageSummary,
) -> PackageResult<PackageSummary> {
    let totals = package_receipt::write_metadata(staging, manifest, files, context)?;
    summary.files = totals.files;
    summary.bytes = totals.bytes;
    context.check()?;
    Ok(summary)
}

struct CompletedManifest {
    manifest: Manifest,
    authored_soc: Option<PackageFile>,
    collision: Option<PackageFile>,
}

fn complete_manifest(
    inputs: &Inputs<'_>,
    scene: &Scene<'_>,
    fallback: Option<&ArchiveDefaultMaterial>,
    staging: &Path,
    context: &PackageWriteContext<'_>,
) -> PackageResult<CompletedManifest> {
    let mut manifest = manifest(inputs);
    let authored_soc = scene
        .authored_soc
        .map(|authored| crate::package_soc_scene::write(staging, authored, context))
        .transpose()?;
    if authored_soc.is_some() {
        manifest.authored_soc = Some(crate::package_soc_scene::ManifestSocScene::new());
    }
    manifest.default_material = fallback.map(ArchiveDefaultMaterial::receipt);
    let mut evidence = match scene.classification {
        Some(assembly) => {
            EntityClassifications::capture(assembly.parts(), assembly.forge_origin())?
                .apply(&mut manifest);
            let light = crate::package_light_placements::capture(assembly, &scene.items, context)?;
            manifest.light_placements = light.placements;
            crate::package_glow::attach(&mut manifest, assembly, context)?;
            SceneFields {
                fields: light.node_fields,
                sources: light.sources,
            }
        }
        None => SceneFields::new(),
    };
    sanitise(&mut manifest);
    meshes::record_triangle_fields(
        inputs.items,
        inputs.plan,
        inputs.meshes,
        &mut evidence,
        context,
    )?;
    package_scene_provenance::attach(&mut manifest, &evidence.fields, &evidence.sources)?;
    manifest.palette_provenance = crate::package_palette_provenance::capture(
        inputs.items,
        inputs.plan,
        inputs.collected,
        context,
    )?;
    record_paint_provenance(&mut manifest, scene.classification)?;
    let (collision, derived) = crate::collision_helpers::write(
        &mut manifest,
        scene.classification,
        inputs.options.lod,
        staging,
        context,
    )?;
    crate::import_cache::attach(&mut manifest, inputs.outcomes, inputs.meshes, derived)?;
    if manifest.nodes.iter().any(|node| {
        node.light
            .is_some_and(crate::manifest_light::Light::is_room_light)
    }) {
        crate::manifest::ROOM_LIGHT_VERSION.clone_into(&mut manifest.version);
    }
    Ok(CompletedManifest {
        manifest,
        authored_soc,
        collision,
    })
}
