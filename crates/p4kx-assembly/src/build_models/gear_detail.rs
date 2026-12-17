// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Selection of an intact landing gear model before deployment.

use std::collections::BTreeMap;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use super::{Loaded, Models, Outcome};
use crate::build::issue;
use crate::flatten::Draft;
use crate::{AssemblyError, AssemblyOptions, Issue, IssueKind, ModelFailure, ModelProvider};

fn has_mesh(lod: &Lod, node: usize) -> bool {
    lod.meshes
        .binary_search_by_key(&node, |mesh| mesh.node)
        .is_ok()
}

// Only geometry between two rendered nodes belongs to a joint chain.
fn missing_link(model: &Model, lod: &Lod) -> bool {
    lod.meshes.iter().any(|mesh| {
        let mut parent = model.nodes.get(mesh.node).and_then(|node| node.parent);
        let mut gap = false;
        for _ in 0..model.nodes.len() {
            let Some(index) = parent else {
                break;
            };
            let Some(node) = model.nodes.get(index) else {
                break;
            };
            if has_mesh(lod, index) {
                return gap;
            }
            gap |= node.geometry_type == Some(0);
            parent = node.parent;
        }
        false
    })
}

// These two reductions separate surfaces inside a single node, leaving the chain intact.
// The signature counts source triangles, including hidden faces.
fn split_arm(model: &Model, lod: &Lod) -> bool {
    const SPLIT_ARMS: [(&str, usize); 2] = [
        ("ARGO_MPUV_LandingGear_Front_Back", 49),
        ("ARGO_MPUV_LandingGear_Right_Arm_geo", 205),
    ];
    lod.level == 3
        && lod.meshes.iter().any(|mesh| {
            let Some(node) = model.nodes.get(mesh.node) else {
                return false;
            };
            SPLIT_ARMS.iter().any(|&(name, triangles)| {
                mesh.indices.as_chunks::<3>().0.len() == triangles
                    && node.name.eq_ignore_ascii_case(name)
            })
        })
}

fn wheel_panel(model: &Model, lod: &Lod) -> Option<u16> {
    let [mesh] = lod.meshes.as_slice() else {
        return None;
    };
    let [panel] = mesh.submeshes.as_slice() else {
        return None;
    };
    let name = &model.nodes.get(mesh.node)?.name;
    (lod.level == 3
        && mesh.origin()?.lod == lod.level
        && panel.index_count > 0
        && panel.index_count == mesh.indices.len()
        && (name.eq_ignore_ascii_case("AEGS_Avenger_LandingGear_Front")
            || name.eq_ignore_ascii_case("AEGS_Avenger_LandingGear_Back")))
    .then_some(panel.material_id)
}

// A simplified wheel uses the black panel finish for the whole strut and tyre.
fn wheel_finishes(library: &MaterialLibrary, panel: u16, mesh: &Mesh) -> bool {
    let has_role = |id, role: &str| {
        library.material(id).is_some_and(|material| {
            material.name.eq_ignore_ascii_case(role)
                && material.is_surface_shader()
                && !material.hidden()
                && material.opacity > 0.0
        })
    };
    let uses_panel = mesh
        .submeshes
        .iter()
        .any(|sub| sub.material_id == panel && sub.index_count > 0);
    uses_panel
        && has_role(panel, "Black_Panels")
        && ["aluminium", "pipes_cables", "powderpaint_dark"]
            .iter()
            .all(|role| {
                mesh.submeshes
                    .iter()
                    .any(|sub| sub.index_count > 0 && has_role(sub.material_id, role))
            })
}

#[derive(Clone, Copy)]
enum Repair {
    PrimaryUvs,
    Articulation,
    Wheel(u16),
}

impl Repair {
    fn needed(gear: &Loaded, lod: &Lod) -> Option<Self> {
        if lod.level == 0 || gear.rig_only || !gear.attachments.is_empty() {
            return None;
        }
        if lod
            .meshes
            .iter()
            .any(|mesh| mesh.non_finite_primary_uvs > 0)
        {
            return Some(Self::PrimaryUvs);
        }
        if missing_link(&gear.model, lod) || split_arm(&gear.model, lod) {
            return Some(Self::Articulation);
        }
        wheel_panel(&gear.model, lod).map(Self::Wheel)
    }

    fn replacement(
        self,
        gear: &Loaded,
        coarse: &Lod,
        provider: &dyn ModelProvider,
        path: &str,
    ) -> Result<Option<Loaded>, ModelFailure> {
        let mut next_level = match self {
            Self::PrimaryUvs => Some(0),
            Self::Articulation | Self::Wheel(_) => coarse.level.checked_sub(1),
        };
        while let Some(level) = next_level {
            let base = Loaded::from_provided(provider.model(path, level)?);
            let [fine] = base.model.lods.as_slice() else {
                break;
            };
            if fine.level > level || !compatible(gear, coarse, &base, fine) {
                break;
            }
            let complete = match self {
                Self::PrimaryUvs => coarse.meshes.len() == fine.meshes.len(),
                Self::Articulation => !missing_link(&base.model, fine),
                Self::Wheel(panel) => {
                    let (Some(name), [mesh]) = (
                        gear.model.material_library.as_deref(),
                        fine.meshes.as_slice(),
                    ) else {
                        break;
                    };
                    if fine.level != level || mesh.origin().is_none_or(|origin| origin.lod != level)
                    {
                        break;
                    }
                    let materials = provider.library(&gear.entry, name);
                    let intact = materials
                        .library()
                        .is_some_and(|library| wheel_finishes(library, panel, mesh));
                    return Ok(intact.then_some(base));
                }
            };
            if complete {
                return Ok(Some(base));
            }
            // A sparse model can supply a finer level than requested.
            next_level = fine.level.checked_sub(1);
        }
        Ok(None)
    }
}

fn compatible(gear: &Loaded, coarse: &Lod, base: &Loaded, fine: &Lod) -> bool {
    let selected_bones = gear.model.bones_of(coarse);
    !base.rig_only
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
        && coarse.meshes.iter().all(|mesh| has_mesh(fine, mesh.node))
}

pub(crate) fn restore(
    drafts: &[Draft<'_>],
    models: &mut Models,
    provider: &dyn ModelProvider,
    options: &AssemblyOptions,
    issues: &mut Vec<Issue>,
) -> Result<(), AssemblyError> {
    if options.lod == 0
        || !drafts
            .iter()
            .any(|draft| draft.gear.is_some() && !draft.hidden)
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
        if draft.gear.is_some() {
            let (_, _, count) = candidates.entry(key).or_insert((draft, path, 0_usize));
            *count += 1;
        }
    }

    for (key, (draft, path, count)) in candidates {
        let Some(Outcome::Loaded(gear)) = models.get_mut(&key) else {
            continue;
        };
        let [coarse] = gear.model.lods.as_slice() else {
            continue;
        };
        let Some(repair) = Repair::needed(gear, coarse) else {
            continue;
        };
        match repair.replacement(gear, coarse, provider, path) {
            Ok(None) => {}
            Ok(Some(base)) => {
                let extra = base
                    .vertices()
                    .saturating_sub(gear.vertices())
                    .saturating_mul(count);
                if extra <= remaining {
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

#[cfg(test)]
mod tests;
