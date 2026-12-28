// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Bind the rig's embedded materials to external shader inputs by piece and slot.

use std::io;
use std::path::Path;

use p4kx_assembly::{ArchiveModels, Armour, ModelProvider};
use p4kx_gltf::{TextureLoader, drawn_materials_with_fallback};

use super::{Collected, LibraryInput, id_of};
use crate::manifest::TEXTURES_FOLDER;
use crate::manifest_rig::Rig;
use crate::package_receipt::{self, PackageFile};
use crate::textures::{self, Outcome};
use crate::{Manifest, PackageError, PackageResult, PackageWriteContext, build};

fn collect(
    armour: &Armour,
    rig: &mut Rig,
    models: &dyn ModelProvider,
    level: u32,
    context: &PackageWriteContext<'_>,
) -> PackageResult<Collected> {
    let mut collected = Collected {
        layer_budget: models.layer_budget(),
        ..Collected::default()
    };
    for (index, (part, binding)) in armour.parts().iter().zip(&mut rig.parts).enumerate() {
        context.check()?;
        let Some(library) = part.materials().library() else {
            continue;
        };
        binding.palette_id = part
            .palette()
            .map(|palette| build::palette_id(collected.palette_index(palette)));
        let input = LibraryInput {
            library,
            entry: part.material_archive_origins().library(),
        };
        collected.folder = part
            .file()
            .rsplit_once(['/', '\\'])
            .map_or_else(String::new, |(folder, _)| {
                folder.replace('\\', "/").to_ascii_lowercase()
            });
        for drawn in drawn_materials_with_fallback(part.model(), part.materials(), level, None) {
            if let Some(position) = drawn.library_index
                && let Some(id) =
                    collected.describe(input, position, Some(&drawn), models, 0, context)?
            {
                rig.surfaces
                    .insert(format!("{index}/{position}"), id_of(id));
            }
        }
    }
    collected.cut_issues();
    collected.library_sources.finish(context)?;
    Ok(collected)
}

pub(crate) fn write(
    manifest: &mut Manifest,
    armour: &Armour,
    textures: &dyn TextureLoader,
    staging: &Path,
    context: &PackageWriteContext<'_>,
) -> PackageResult<Vec<PackageFile>> {
    let Some(archive) = context.shader_source else {
        return Ok(Vec::new());
    };
    let rig = manifest
        .meshes
        .first_mut()
        .and_then(|mesh| mesh.rig.as_mut())
        .ok_or_else(|| PackageError::write(staging, io::Error::other("missing character rig")))?;
    let mut collected = collect(
        armour,
        rig,
        &ArchiveModels::new(archive),
        manifest.options.lod,
        context,
    )?;
    crate::shader_graphs::request_tables(&mut collected, staging)?;
    collected.resolve_normals(context.texture_source.map_or(textures, |source| source));
    let outcomes = textures::write_all(
        &collected.wanted,
        crate::import_cache::atlas::Requests::default(),
        textures,
        manifest.options.texture_mip,
        &staging.join(TEXTURES_FOLDER),
        context,
    )?
    .outcomes;
    manifest.materials = build::materials(&collected, |position| {
        matches!(outcomes.get(position), Some(Outcome::Written { .. }))
            .then(|| textures::id_of(position))
    });
    manifest.textures = build::textures(&collected, &outcomes);
    manifest.palettes = build::palettes(&collected);
    manifest
        .issues
        .extend(build::texture_issues(&collected, &outcomes));
    let mut files = collected.library_sources.write_authored(staging, context)?;
    manifest.material_libraries = collected.library_sources.descriptions().cloned().collect();
    files.extend(package_receipt::scene_files(Vec::new(), &outcomes, None));
    Ok(files)
}
