// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

use p4kx_model::{Lod, MaterialLibrary, Model, ModelFile};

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

pub(super) fn budget(
    raw: &Model,
    finer: &Model,
    lod: &Lod,
    lib: &MaterialLibrary,
    names: &[&str],
) -> Result<(), Box<dyn Error>> {
    let selected = raw.lods.first().ok_or("source level")?;
    let fine = finer.lods.first().ok_or("finer level")?;
    let mut added = 0;
    for mesh in &lod.meshes {
        if mesh.origin().ok_or("mesh source")?.lod == fine.level {
            let current = pair::mesh(selected, mesh.node).map_or(0, |m| m.positions.len());
            added += mesh
                .positions
                .len()
                .checked_sub(current)
                .ok_or("extra vertices")?;
        }
    }
    let select = |budget| {
        build_shell::replacements(
            build_shell::candidates(raw, lib),
            raw,
            finer,
            lib,
            ModelFile::LodGeometry(fine.level),
            budget,
        )
    };
    let partial = select(added.checked_sub(1).ok_or("empty group")?);
    if names.contains(&"Wing_Right") {
        let flaps = raw
            .nodes
            .iter()
            .enumerate()
            .filter_map(|(id, node)| {
                matches!(node.name.as_str(), "WingFlap_Right" | "Wingflap_Left").then_some(id)
            })
            .collect::<BTreeSet<_>>();
        assert_eq!(partial, flaps, "{names:?} only the flap pair fits");
        let flap_cost = supports::cost(&flaps, raw, selected, fine, lib).ok_or("flap cost")?;
        assert_eq!(select(flap_cost), flaps, "{names:?} exact flap budget");
        assert!(
            select(flap_cost.checked_sub(1).ok_or("flap group")?).is_empty(),
            "{names:?} both flaps required"
        );
    } else if names.contains(&"body") {
        let body = hierarchy::unique(raw, "body").ok_or("body")?;
        let panels = select(added)
            .into_iter()
            .filter(|&id| id != body)
            .collect::<BTreeSet<_>>();
        assert_eq!(panels.len() + 1, names.len(), "{names:?}");
        assert_eq!(partial, panels, "{names:?} only the wing shells fit");
        let cost = supports::cost(&panels, raw, selected, fine, lib).ok_or("panel cost")?;
        assert_eq!(select(cost), panels);
        assert!(select(cost.checked_sub(1).ok_or("panel group")?).is_empty());
    } else {
        assert!(partial.is_empty(), "{names:?} entire group required");
    }
    assert_eq!(select(added).len(), names.len(), "{names:?}");
    Ok(())
}
