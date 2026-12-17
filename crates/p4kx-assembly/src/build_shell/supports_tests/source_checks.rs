// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

use p4kx_model::{Lod, MaterialLibrary, Mesh, Model};

use crate::Part;
use crate::build_shell::{self, hierarchy, pair, supports};

pub(super) fn provenance(
    root: &Part,
    model: &Model,
    selected: &Lod,
    expected: &BTreeMap<&str, &Lod>,
) -> Result<(), Box<dyn Error>> {
    let path = root.geometry().ok_or("path")?;
    let lod = model.lods.first().ok_or("assembly level")?;
    assert_eq!(lod.level, selected.level, "{path}");
    assert!(lod.meshes.is_sorted_by_key(|mesh| mesh.node));
    let mut restored = 0;
    for mesh in &lod.meshes {
        let name = &model.nodes.get(mesh.node).ok_or("node")?.name;
        let origin = mesh.origin().ok_or("source")?;
        let source = if let Some(&original) = expected.get(name.as_str()) {
            restored += 1;
            original
        } else {
            selected
        };
        assert_eq!(origin.lod, source.level, "{path} {name}");
        assert!(source.meshes.contains(mesh), "{path} {name}");
        assert!(model.chunks.iter().any(|chunk| origin.matches_chunk(chunk)));
        let backing = root
            .model_archive_sources()
            .iter()
            .filter(|s| s.file() == origin.file && s.origin().is_some() && s.supplies(model));
        assert_eq!(backing.count(), 1, "{name}");
    }
    assert_eq!(restored, expected.len(), "{path}");
    Ok(())
}

pub(super) fn added_vertices<'a>(
    meshes: impl Iterator<Item = &'a Mesh>,
    selected: &Lod,
    fine: &Lod,
) -> Result<usize, Box<dyn Error>> {
    let mut added = 0;
    for mesh in meshes {
        if mesh.origin().ok_or("mesh source")?.lod == fine.level {
            let current = pair::mesh(selected, mesh.node).map_or(0, |m| m.positions.len());
            added += mesh
                .positions
                .len()
                .checked_sub(current)
                .ok_or("extra vertices")?;
        }
    }
    Ok(added)
}

pub(super) fn required_nodes(
    raw: &Model,
    names: &[&str],
) -> Result<BTreeSet<usize>, Box<dyn Error>> {
    names
        .iter()
        .map(|name| {
            hierarchy::unique(raw, name)
                .ok_or_else(|| format!("missing or ambiguous node {name}").into())
        })
        .collect()
}

pub(super) const ECLIPSE: &[&str] = &[
    "body",
    "wing_left_broken",
    "wing_right_broken",
    "ladder_door",
    "helper_nose_00",
    "fins_tail",
    "wing_left",
    "wing_left_2D_dmg",
    "wing_right",
    "tail",
    "nose",
    "front_gearbay_door_left",
    "front_gearbay_door_right",
];

fn eclipse_core(
    raw: &Model,
    coarse: &Lod,
    fine: &Lod,
    lib: &MaterialLibrary,
) -> Result<BTreeSet<usize>, Box<dyn Error>> {
    let core = required_nodes(raw, ECLIPSE)?;
    let left = hierarchy::unique(raw, "wingtip_left").ok_or("left tip")?;
    let mut unpaired = fine.clone();
    let mesh = unpaired
        .meshes
        .iter_mut()
        .find(|mesh| mesh.node == left)
        .ok_or("left mesh")?;
    // Keep material IDs and triangle counts identical while removing one decal footprint.
    for sub in &mesh.submeshes {
        if lib
            .material(sub.material_id)
            .is_some_and(|m| m.name == "ext_decals")
        {
            mesh.indices
                .get_mut(sub.first_index..sub.first_index + sub.index_count)
                .ok_or("decal range")?
                .fill(0);
        }
    }
    let group = supports::find(raw, coarse, lib).ok_or("delta wing")?;
    let selected = group.select(raw, coarse, &unpaired, lib, usize::MAX);
    assert_eq!(selected.as_ref(), Some(&core), "unpaired tip markings");
    Ok(core)
}

fn first_group(names: &[&str]) -> Option<&'static [&'static str]> {
    if names.contains(&"tail_wing_right") {
        Some(&["dmg_body"])
    } else if names == super::TYILUI {
        super::TYILUI.get(..5)
    } else if names == super::HYUN {
        super::HYUN.get(..5)
    } else if names == super::recessed::IRONCLAD {
        Some(&["body_mid", "vtol_nacelle_left", "vtol_nacelle_right"])
    } else if names == super::recessed::CUTLASS || names == ["Body", "EngineHousing"] {
        Some(&["Body"])
    } else if names.contains(&"Pod_damage") {
        Some(&["Pod", "Pod_damage"])
    } else if names.contains(&"spoiler_mid") {
        Some(&["spoiler_mid", "spoiler_mid_guts"])
    } else {
        None
    }
}

fn group_budgets(
    sections: &[&[&str]],
    raw: &Model,
    selected: &Lod,
    fine: &Lod,
    select: impl Fn(usize) -> BTreeSet<usize>,
) -> Result<(), Box<dyn Error>> {
    let mut groups = Vec::new();
    for &names in sections {
        let nodes = required_nodes(raw, names)?;
        let meshes = fine.meshes.iter().filter(|mesh| nodes.contains(&mesh.node));
        let cost = added_vertices(meshes, selected, fine)?;
        groups.push((nodes, cost));
    }
    let mut total = 0_usize;
    for (_, cost) in &groups {
        total += cost;
        for limit in [total, total.checked_sub(1).ok_or("cover budget")?] {
            let mut remaining = limit;
            let mut expected = BTreeSet::new();
            for (nodes, count) in &groups {
                if let Some(spare) = remaining.checked_sub(*count) {
                    expected.extend(nodes);
                    remaining = spare;
                }
            }
            assert_eq!(select(limit), expected, "cover limit {limit}");
        }
    }
    Ok(())
}

fn ordered_groups(names: &[&str]) -> Option<&'static [&'static [&'static str]]> {
    if names.contains(&"component_housing_mesh") {
        Some(&super::recessed::PULSE_GROUPS)
    } else if names.contains(&"Flap_Top_left") {
        Some(&super::underside::TERRAPIN_GROUPS)
    } else {
        None
    }
}

fn asgard_budget(
    raw: &Model,
    selected: &Lod,
    fine: &Lod,
    select: impl Fn(usize) -> BTreeSet<usize> + Copy,
) -> Result<(), Box<dyn Error>> {
    let wings = required_nodes(raw, super::joints::ASGARD_WINGS)?;
    check_partial(selected, fine, &wings, select)?;
    let meshes = fine.meshes.iter().filter(|mesh| wings.contains(&mesh.node));
    let cost = added_vertices(meshes, selected, fine)?;
    let extra = |limit| {
        let mut selected = select(cost + limit);
        assert!(wings.is_subset(&selected));
        selected.retain(|node| !wings.contains(node));
        selected
    };
    group_budgets(&super::joints::ASGARD_GROUPS, raw, selected, fine, extra)
}

pub(super) fn budget(
    raw: &Model,
    finer: &Model,
    lod: &Lod,
    lib: &MaterialLibrary,
    names: &[&str],
) -> Result<(), Box<dyn Error>> {
    let selected = raw.lods.first().ok_or("source level")?;
    let fine = finer.lods.first().ok_or("finer level")?;
    let added = added_vertices(lod.meshes.iter(), selected, fine)?;
    let input = build_shell::geometry(fine.level);
    let select = |budget| {
        let candidates = build_shell::candidates(raw, lib);
        build_shell::replacements(candidates, raw, finer, lib, input, budget)
    };
    let complete = select(added);
    assert_eq!(complete, required_nodes(raw, names)?, "{names:?}");
    if names.contains(&"Front_Bot") {
        return argo_budget(raw, selected, fine, lib, complete, select);
    }
    if let Some(groups) = ordered_groups(names) {
        return group_budgets(groups, raw, selected, fine, select);
    }
    if names.starts_with(super::joints::ASGARD_WINGS) {
        return asgard_budget(raw, selected, fine, select);
    }
    partial_budget(raw, fine, lib, names, complete, added, select)
}

fn partial_budget(
    raw: &Model,
    fine: &Lod,
    lib: &MaterialLibrary,
    names: &[&str],
    mut complete: BTreeSet<usize>,
    added: usize,
    select: impl Fn(usize) -> BTreeSet<usize>,
) -> Result<(), Box<dyn Error>> {
    let selected = raw.lods.first().ok_or("source level")?;
    let exact = |nodes: &BTreeSet<usize>| -> Result<usize, Box<dyn Error>> {
        let limit = supports::cost(nodes, raw, selected, fine, lib).ok_or("group cost")?;
        assert_eq!(&select(limit), nodes);
        Ok(limit)
    };
    let mut partial = select(added.checked_sub(1).ok_or("empty group")?);
    if names == super::TYILUI {
        assert!(complete.remove(&hierarchy::unique(raw, "body").ok_or("body")?));
        assert_eq!(partial, complete);
        partial = select(exact(&complete)?.checked_sub(1).ok_or("plating budget")?);
    }
    let expected = if let Some(first) = first_group(names) {
        required_nodes(raw, first)?
    } else if names.starts_with(ECLIPSE) {
        eclipse_core(raw, selected, fine, lib)?
    } else if names == super::joints::STINGRAY {
        let wings = required_nodes(raw, &["body", "wing_left", "wing_right"])?;
        assert_eq!(partial, wings);
        exact(&wings)?;
        let cover = required_nodes(raw, &["body", "flap_component_bay"])?;
        partial = select(exact(&cover)?.checked_sub(1).ok_or("cover budget")?);
        required_nodes(raw, &["body"])?
    } else if names.iter().any(|n| n.starts_with("mesh_door_fan_")) {
        assert!(complete.remove(&hierarchy::unique(raw, "Nose").ok_or("nose")?));
        complete
    } else if names.contains(&"Wing_Right") {
        let mut wings = complete;
        for part in ["Nose", "Body", "Tail"] {
            assert!(wings.remove(&hierarchy::unique(raw, part).ok_or("hull section")?));
        }
        assert_eq!(partial, wings);
        partial = select(exact(&wings)?.checked_sub(1).ok_or("wings")?);
        required_nodes(raw, &["WingFlap_Right", "Wingflap_Left"])?
    } else if names == super::WINGS {
        assert!(complete.remove(&hierarchy::unique(raw, "body").ok_or("body")?));
        complete
    } else {
        BTreeSet::new()
    };
    assert_eq!(partial, expected, "{names:?} partial group");
    if !expected.is_empty() {
        check_partial(selected, fine, &expected, select)?;
    }
    Ok(())
}

fn argo_budget(
    raw: &Model,
    selected: &Lod,
    fine: &Lod,
    lib: &MaterialLibrary,
    mut nodes: BTreeSet<usize>,
    select: impl Fn(usize) -> BTreeSet<usize>,
) -> Result<(), Box<dyn Error>> {
    let cost = |group: &BTreeSet<usize>| {
        supports::cost(group, raw, selected, fine, lib).ok_or("hull cost")
    };
    let moth = raw.name.eq_ignore_ascii_case("argo_moth.cga");
    let last = if moth {
        super::argo::GRID
    } else {
        super::argo::CRADLE
    };
    let meshes = fine.meshes.iter().filter(|mesh| nodes.contains(&mesh.node));
    let full = added_vertices(meshes, selected, fine)?;
    let trim = required_nodes(raw, last)?;
    for node in &trim {
        assert!(nodes.remove(node));
    }
    assert_eq!(select(full.checked_sub(1).ok_or("frame budget")?), nodes);
    let check_trim = |group: &BTreeSet<usize>, budget| -> Result<(), Box<dyn Error>> {
        let mut actual = select(budget);
        if moth && cost(group)? + cost(&trim)? <= budget {
            for id in &trim {
                assert!(actual.remove(id));
            }
        }
        assert_eq!(
            &actual, group,
            "only complete groups may take the remaining space"
        );
        Ok(())
    };
    let total = cost(&nodes)?;
    assert_eq!(select(total), nodes);
    let forward = required_nodes(raw, super::argo::FORWARD)?;
    for &node in &forward {
        assert!(nodes.remove(&node));
    }
    let remaining = total.checked_sub(1).ok_or("forward budget")?;
    check_trim(&nodes, remaining)?;
    assert_eq!(select(cost(&nodes)?), nodes);
    assert!(nodes.remove(&hierarchy::unique(raw, "Rear_Side_Pods").ok_or("pods")?));
    assert!(nodes.remove(&hierarchy::unique(raw, "Dmg_Rear").ok_or("lining")?));
    let total = cost(&nodes)?;
    assert_eq!(select(total), nodes);
    assert!(nodes.remove(&hierarchy::unique(raw, "Front_Bot").ok_or("floor")?));
    assert_eq!(select(cost(&nodes)?), nodes);
    let limited = total.checked_sub(1).ok_or("floor budget")?;
    let with_lift = nodes.union(&forward).copied().collect();
    let expected = if cost(&with_lift)? <= limited {
        with_lift
    } else {
        nodes
    };
    check_trim(&expected, limited)?;
    let mounts = required_nodes(raw, super::argo::MOUNTS)?;
    check_partial(selected, fine, &mounts, select)
}

pub(super) fn check_partial(
    selected: &Lod,
    fine: &Lod,
    expected: &BTreeSet<usize>,
    select: impl Fn(usize) -> BTreeSet<usize>,
) -> Result<(), Box<dyn Error>> {
    let meshes = fine
        .meshes
        .iter()
        .filter(|mesh| expected.contains(&mesh.node));
    let cost = added_vertices(meshes, selected, fine)?;
    assert_eq!(&select(cost), expected, "exact partial budget");
    assert!(
        select(cost.checked_sub(1).ok_or("partial group")?).is_empty(),
        "entire group required"
    );
    Ok(())
}
