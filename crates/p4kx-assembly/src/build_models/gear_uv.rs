// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selection of a landing gear's intact texture coordinates before deployment.

use std::collections::BTreeMap;

use super::{Loaded, Models, Outcome};
use crate::build::issue;
use crate::flatten::Draft;
use crate::{AssemblyError, AssemblyOptions, Issue, IssueKind, ModelFailure, ModelProvider};

fn damaged(gear: &Loaded) -> bool {
    let [lod] = gear.model.lods.as_slice() else {
        return false;
    };
    lod.level > 0
        && !gear.rig_only
        && gear.attachments.is_empty()
        && lod
            .meshes
            .iter()
            .any(|mesh| mesh.non_finite_primary_uvs > 0)
}

fn compatible(gear: &Loaded, base: &Loaded) -> bool {
    let ([coarse], [fine]) = (gear.model.lods.as_slice(), base.model.lods.as_slice()) else {
        return false;
    };
    let selected_bones = gear.model.bones_of(coarse);
    fine.level == 0
        && !base.rig_only
        && base.attachments.is_empty()
        && gear.entry == base.entry
        && gear.cdf_model_sources == base.cdf_model_sources
        && gear.cdf_material == base.cdf_material
        && gear.left_out == base.left_out
        && gear.skeleton == base.skeleton
        && gear.model.material_library == base.model.material_library
        && gear.model.nodes == base.model.nodes
        && selected_bones == base.model.bones_of(fine)
        && fine
            .meshes
            .iter()
            .all(|mesh| mesh.non_finite_primary_uvs == 0 && !mesh.indices.is_empty())
        && coarse
            .meshes
            .iter()
            .map(|mesh| mesh.node)
            .eq(fine.meshes.iter().map(|mesh| mesh.node))
}

pub(crate) fn restore(
    drafts: &[Draft<'_>],
    models: &mut Models,
    provider: &dyn ModelProvider,
    options: &AssemblyOptions,
    issues: &mut Vec<Issue>,
) -> Result<(), AssemblyError> {
    if options.lod == 0
        || !models
            .values()
            .any(|outcome| matches!(outcome, Outcome::Loaded(model) if damaged(model)))
    {
        return Ok(());
    }

    // The part budget counts each placement, including shared left and right gear.
    let mut remaining = options.max_vertices;
    let mut candidates = BTreeMap::new();
    for draft in drafts.iter().filter(|draft| !draft.hidden) {
        let (Some(key), Some(path)) = (draft.model_key(), draft.geometry_path()) else {
            continue;
        };
        let Some(Outcome::Loaded(model)) = models.get(&key) else {
            continue;
        };
        remaining = remaining.saturating_sub(model.vertices());
        if draft.gear.is_some() && damaged(model) {
            let (_, _, count) = candidates.entry(key).or_insert((draft, path, 0_usize));
            *count += 1;
        }
    }

    for (key, (draft, path, count)) in candidates {
        let Some(Outcome::Loaded(gear)) = models.get_mut(&key) else {
            continue;
        };
        match provider.model(path, 0) {
            Ok(original) => {
                let base = Loaded::from_provided(original);
                let extra = base
                    .vertices()
                    .saturating_sub(gear.vertices())
                    .saturating_mul(count);
                if extra <= remaining && compatible(gear, &base) {
                    remaining -= extra;
                    *gear = base;
                }
            }
            Err(ModelFailure::Fatal(error)) => return Err(AssemblyError::Provider(error)),
            Err(error) => issues.push(issue(
                draft,
                IssueKind::GeometryUnreadable {
                    path: path.to_owned(),
                    reason: error.to_string(),
                },
            )),
        }
    }
    Ok(())
}
