// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use p4kx_assembly::{Armour, ArmourPart, CharacterAnimations, PartOrigin};
use p4kx_gltf::{GlbOptions, GlbSummary, GltfError, MeshVertexMap, TextureLoader};

use crate::build::assembly_issue;
use crate::character_body_zones::ObserveBodyZones;
use crate::manifest::{CharacterSource, EntityRef, Manifest, Node, NodeKind, Source};
use crate::manifest_rig::{Rig, RigClip, RigPart, RigPartOrigin};
use crate::mesh_vertex_map::Writer;
use crate::rig_package::{RigScene, RigWriter, WrittenRig, rig_manifest, write_rig_package};
use crate::{PackageInfo, PackageResult, PackageSummary};

/// A Character ready to be written as a package: its [`Armour`] with the body, head and pieces it
/// wears, and the animations fitted to it by [`Armour::animate`].
#[derive(Debug, Clone, Copy)]
pub struct CharacterScene<'a> {
    name: &'a str,
    armour: &'a Armour,
    animations: &'a CharacterAnimations<'a>,
    chf: Option<&'a str>,
    loadout: Option<&'a str>,
    body_zones: bool,
}

impl<'a> CharacterScene<'a> {
    /// Records the CHF file the head came from and the Loadout the pieces came from, as
    /// `source.character` states them; a folder in `chf` is dropped.
    #[must_use]
    pub const fn with_origin(mut self, chf: Option<&'a str>, loadout: Option<&'a str>) -> Self {
        self.chf = chf;
        self.loadout = loadout;
        self
    }

    /// Includes original body zones and their emitted geometry addresses in the package.
    #[must_use]
    pub const fn with_body_zones(mut self) -> Self {
        self.body_zones = true;
        self
    }

    /// Names the Character `name`, the name of the package's root node, wearing `armour` with
    /// `animations`.
    #[must_use]
    pub const fn new(
        name: &'a str,
        armour: &'a Armour,
        animations: &'a CharacterAnimations<'a>,
    ) -> Self {
        Self {
            name,
            armour,
            animations,
            chf: None,
            loadout: None,
            body_zones: false,
        }
    }
}

/// Writes a Character as a package into the folder `out`.
///
/// The package is the folder of [`write_package`](crate::write_package) with one mesh: `meshes/
/// m0001.glb` is the Character as [`Armour::write_glb_animated_with`] writes it, the skeleton as
/// bone nodes, one skin over them, a skinned mesh per part, the morph targets of the parts and the
/// animations, and the manifest has one node of the kind `character` that draws it. The mesh's
/// `rig` lists the parts, morph targets and animations. The materials of the Character are in the
/// GLB file: plain colours with `options.materials` set to colours, otherwise the textures
/// embedded at `options.texture_mip`. Compiled shaders also use external textures. `info` supplies the
/// Channel and Build the manifest records.
///
/// `out` is treated as in [`write_package`](crate::write_package): checked before anything is
/// done, written into a temporary folder next to it which replaces it once complete, polled for
/// `cancelled` while the file is written.
///
/// # Errors
///
/// Returns [`crate::PackageError::Refused`] when `out` lies inside a Star Citizen installation,
/// [`crate::PackageError::NotAPackage`] when `out` is something else than an empty folder or a package,
/// [`crate::PackageError::Mesh`] when the Character does not fit in a GLB file,
/// [`crate::PackageError::Write`] when a file or folder cannot be written and
/// [`crate::PackageError::Cancelled`] when `cancelled` returned true.
pub fn write_character_package(
    character: &CharacterScene<'_>,
    textures: &dyn TextureLoader,
    options: &GlbOptions,
    info: &PackageInfo,
    out: &Path,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> PackageResult<PackageSummary> {
    let observed = AtomicBool::new(false);
    write_character_package_with_context(
        character,
        textures,
        options,
        info,
        out,
        &crate::PackageWriteContext::standalone(cancelled, &observed),
    )
}

/// Writes a Character package with source protection at every output boundary.
///
/// # Errors
/// Returns protection, cancellation, package validation, mesh or file failures.
pub fn write_character_package_with_context(
    character: &CharacterScene<'_>,
    textures: &dyn TextureLoader,
    options: &GlbOptions,
    info: &PackageInfo,
    out: &Path,
    context: &crate::PackageWriteContext<'_>,
) -> PackageResult<PackageSummary> {
    let mesh_options = if context.shader_source.is_some() {
        options.with_rig_sources()
    } else {
        *options
    };
    write_rig_package(
        out,
        character.name,
        &mesh_options.with_rig_shaders(),
        context,
        |options, writer, map| write_mesh(character, textures, options, writer, map, context),
        |written, staging| {
            let mut manifest = manifest(character, info, options, written);
            let files = crate::collect::rig::write(
                &mut manifest,
                character.armour,
                textures,
                staging,
                context,
            )?;
            Ok((manifest, files))
        },
    )
}

fn write_mesh(
    character: &CharacterScene<'_>,
    textures: &dyn TextureLoader,
    options: &GlbOptions,
    writer: &mut RigWriter<'_, '_>,
    map: Option<&mut Writer>,
    context: &crate::PackageWriteContext<'_>,
) -> Result<WrittenRig, GltfError> {
    let armour = character.armour;
    let animations = character.animations;
    let mut map = map;
    let mut zones = character
        .body_zones
        .then(|| ObserveBodyZones::new(armour, options.lod));
    let observe = map.is_some() || zones.is_some();
    let mut visitor = |row: MeshVertexMap<'_>, part: &ArmourPart| {
        if let Some(map) = map.as_deref_mut() {
            map.observe(&row, part.model(), part.model_archive_sources(), context)?;
        }
        if let Some(zones) = &mut zones {
            zones.observe(&row, part)?;
        }
        Ok(())
    };
    let mounts = armour
        .parts()
        .iter()
        .any(|part| part.mount_source().is_some());
    let (summary, emission) = match (mounts, observe) {
        (true, true) => armour
            .write_glb_animated_observed_with_vertex_origins(
                animations,
                options,
                textures,
                writer,
                &mut visitor,
            )
            .map(|(summary, emission)| (summary, Some(emission))),
        (true, false) => armour
            .write_glb_animated_observed(animations, options, textures, writer)
            .map(|(summary, emission)| (summary, Some(emission))),
        (false, true) => armour
            .write_glb_with_vertex_origins(animations, options, textures, writer, &mut visitor)
            .map(|summary| (summary, None)),
        (false, false) => armour
            .write_glb_animated_with(animations, options, textures, writer)
            .map(|summary| (summary, None)),
    }?;
    let worn_origins = emission
        .as_ref()
        .map(|emission| armour.worn_mount_origins(emission))
        .transpose()
        .map_err(|error| GltfError::Write(io::Error::other(error)))?;
    Ok(WrittenRig {
        scene_fields: crate::character_clip_origins::capture(animations, &summary)
            .map_err(GltfError::Write)?,
        summary,
        worn_origins,
        body_zones: zones
            .map(|zones| zones.finish(armour))
            .transpose()
            .map_err(GltfError::Write)?,
    })
}

fn source(character: &CharacterScene<'_>, info: &PackageInfo) -> Source {
    Source {
        channel: info.channel.clone(),
        build: info.build.clone(),
        entity: EntityRef {
            class_name: character.name.to_owned(),
            guid: String::new(),
            classification: None,
        },
        character: Some(CharacterSource {
            name: character.name.to_owned(),
            body: character.armour.variant().code().to_owned(),
            chf: character
                .chf
                .and_then(|chf| Path::new(chf.trim_end_matches(['/', '\\'])).file_name())
                .map(|name| name.to_string_lossy().into_owned()),
            loadout: character.loadout.map(str::to_owned),
        }),
    }
}

fn manifest(
    character: &CharacterScene<'_>,
    info: &PackageInfo,
    options: &GlbOptions,
    written: &GlbSummary,
) -> Manifest {
    let armour = character.armour;
    let scene = RigScene {
        source: source(character, info),
        node: Node {
            kind: NodeKind::Character,
            name: character.name.to_owned(),
            path: String::new(),
            parent: None,
            entity: None,
            light: None,
            mesh: None,
            translation: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0; 3],
        },
        geometry: None,
        rig: rig(armour, written),
        issues: armour
            .issues()
            .iter()
            .chain(character.animations.issues())
            .map(assembly_issue)
            .collect(),
    };
    let mut manifest = rig_manifest(scene, info, options, written);
    if written.default_material_ids > 0 {
        manifest.default_material = armour
            .default_material(options.lod)
            .map(p4kx_extraction::ArchiveDefaultMaterial::receipt);
    }
    manifest
}

fn rig(armour: &Armour, written: &GlbSummary) -> Rig {
    Rig {
        body: Some(armour.variant().code().to_owned()),
        worn_mount_provenance: None,
        surfaces: std::collections::BTreeMap::new(),
        body_zones: None,
        skeleton: armour.skeleton_file().to_owned(),
        bones: written.bones,
        skinned_meshes: written.skinned_meshes,
        morph_targets: written.morph_targets,
        embedded_textures: written.textures,
        parts: armour
            .parts()
            .iter()
            .map(|part| RigPart {
                palette_id: None,
                name: part.name().to_owned(),
                origin: match part.origin() {
                    PartOrigin::Body => RigPartOrigin::Body,
                    _ => RigPartOrigin::Piece,
                },
                file: part.file().to_owned(),
                morph_targets: part.morphs().len(),
            })
            .collect(),
        animations: written
            .animations
            .iter()
            .filter(|animation| animation.channels > 0)
            .map(|animation| RigClip {
                name: animation.name.clone(),
                duration_seconds: animation.duration_seconds,
                additive: animation.additive,
                channels: animation.channels,
                keys: animation.keys,
            })
            .collect(),
    }
}
