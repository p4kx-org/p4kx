// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Keeps rigid shell surfaces together when simplification exposes their lining.

mod coverage;
mod pair;

use std::collections::BTreeSet;
use std::sync::Arc;

use p4kx_extraction::ModelArchiveSource;
use p4kx_model::{MaterialLibrary, Model, ModelFile};

use self::pair::Pair;
use crate::{AssemblyError, ModelFailure, ModelProvider, Part, ProvidedModel};

fn source(files: &[ModelArchiveSource], input: ModelFile) -> Option<&ModelArchiveSource> {
    let mut matching = files.iter().filter(|source| source.file() == input);
    let first = matching.next()?;
    (matching.next().is_none() && first.origin().is_some()).then_some(first)
}

fn compatible<'a>(part: &Part, candidate: &'a ProvidedModel) -> Option<&'a ModelArchiveSource> {
    let model = part.model()?;
    let base = &candidate.model;
    let ([coarse], [fine]) = (model.lods.as_slice(), base.lods.as_slice()) else {
        return None;
    };
    let selected = part.model_archive_sources();
    let bones = model.bones_of(coarse);
    let other = candidate.archive_sources();
    let orig = source(selected, ModelFile::Model)?.origin()?;
    let same = source(other, ModelFile::Model)?.origin()?;
    if !orig.binding().is_same_entry(&same.binding())
        || fine.level >= coarse.level
        || model.nodes != base.nodes
        || model.material_library != base.material_library
        || bones != base.bones_of(fine)
        || candidate.declared_rig.is_some()
        || candidate.cdf_model_sources.is_some()
        || !candidate.attachments.is_empty()
    {
        return None;
    }
    let input = if fine.level == 0 {
        ModelFile::Geometry
    } else {
        ModelFile::LodGeometry(fine.level)
    };
    if selected.iter().any(|original| original.file() == input) {
        return None;
    }
    source(other, input)
}

#[derive(Default)]
struct Candidates {
    pairs: Vec<Pair>,
    combined: Vec<usize>,
}

fn candidates(model: &Model, library: &MaterialLibrary) -> Candidates {
    let [level] = model.lods.as_slice() else {
        return Candidates::default();
    };
    if level.level == 0 {
        return Candidates::default();
    }
    let mut candidates = Candidates::default();
    let mut unique = BTreeSet::new();
    let mut shared = BTreeSet::new();
    for child in &level.meshes {
        if let Some(pair) = Pair::find(model, level, child, library) {
            for node in pair.nodes() {
                if !unique.insert(node) {
                    shared.insert(node);
                }
            }
            candidates.pairs.push(pair);
        } else if pair::combined(child, library) {
            candidates.combined.push(child.node);
        }
    }
    candidates
        .pairs
        .retain(|pair| pair.nodes().iter().all(|node| !shared.contains(node)));
    candidates
}

fn replacements(
    candidates: Candidates,
    model: &Model,
    base: &Model,
    library: &MaterialLibrary,
    input: ModelFile,
    mut spare: usize,
) -> BTreeSet<usize> {
    let mut nodes = BTreeSet::new();
    let ([coarse], [fine]) = (model.lods.as_slice(), base.lods.as_slice()) else {
        return nodes;
    };
    for pair in candidates.pairs {
        let Some(cost) = pair.cost(model, coarse, fine, library) else {
            continue;
        };
        if cost <= spare {
            nodes.extend(pair.nodes());
            spare -= cost;
        }
    }
    for node in candidates.combined {
        if nodes.contains(&node) {
            continue;
        }
        if let Some(cost) = pair::combined_cost(model, node, coarse, fine, library)
            && cost <= spare
        {
            nodes.insert(node);
            spare -= cost;
        }
    }
    for mesh in fine.meshes.iter().filter(|mesh| nodes.contains(&mesh.node)) {
        let Some(origin) = mesh.origin() else {
            return BTreeSet::new();
        };
        let chunk = base.chunks.iter().find(|c| origin.matches_chunk(c));
        if origin.file != input
            || origin.lod != fine.level
            || !chunk.is_some_and(|c| model.chunks.contains(c))
        {
            return BTreeSet::new();
        }
    }
    nodes
}

fn restore_surfaces(
    root: &mut Part,
    candidates: Candidates,
    mut candidate: ProvidedModel,
    spare: usize,
) {
    let Some(input) = compatible(root, &candidate) else {
        return;
    };
    let Some(library) = root.materials.status.library() else {
        return;
    };
    let Some(model) = root.model.as_mut().and_then(Arc::get_mut) else {
        return;
    };
    let nodes = replacements(
        candidates,
        model,
        &candidate.model,
        library,
        input.file(),
        spare,
    );
    if nodes.is_empty() {
        return;
    }
    let input = input.clone();
    let ([coarse], [fine]) = (
        model.lods.as_mut_slice(),
        candidate.model.lods.as_mut_slice(),
    ) else {
        return;
    };
    let selected = |mesh: &&mut p4kx_model::Mesh| nodes.contains(&mesh.node);
    let meshes = coarse.meshes.iter_mut().filter(selected);
    let originals = fine.meshes.iter_mut().filter(selected);
    for (mesh, original) in meshes.zip(originals) {
        std::mem::swap(mesh, original);
    }
    let mut inputs = root.model_archive_sources.to_vec();
    inputs.push(input);
    root.model_archive_sources = inputs.into();
}

pub(crate) fn restore(
    root: Option<&mut Part>,
    provider: &dyn ModelProvider,
    spare: usize,
) -> Result<(), AssemblyError> {
    let Some(root) = root else {
        return Ok(());
    };
    let (Some(model), Some(library), Some(path)) =
        (root.model(), root.materials().library(), root.geometry())
    else {
        return Ok(());
    };
    if root.is_cdf_rig_only()
        || root.model_definition_origin().is_some()
        || !root.attachments().is_empty()
        || !path
            .rsplit_once('.')
            .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("cga"))
        || source(root.model_archive_sources(), ModelFile::Model).is_none()
    {
        return Ok(());
    }
    let surfaces = candidates(model, library);
    if surfaces.pairs.is_empty() && surfaces.combined.is_empty() {
        return Ok(());
    }
    let [level] = model.lods.as_slice() else {
        return Ok(());
    };
    // Prefer the first simplified level over the full-resolution mesh on distant levels.
    let reference = u32::from(level.level > 1);
    match provider.model(path, reference) {
        Ok(candidate) => restore_surfaces(root, surfaces, candidate, spare),
        Err(ModelFailure::Fatal(error)) => return Err(AssemblyError::Provider(error)),
        Err(ModelFailure::Missing | ModelFailure::Unreadable { .. }) => return Ok(()),
    }
    Ok(())
}
