// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Resolves shell nodes without accepting ambiguous names or reparented meshes.

use p4kx_model::Model;

pub(super) fn unique(model: &Model, name: &str) -> Option<usize> {
    let mut matches = model
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| node.name.eq_ignore_ascii_case(name));
    let (index, _) = matches.next()?;
    matches.next().is_none().then_some(index)
}

pub(super) fn child(model: &Model, parent: usize, name: &str) -> Option<usize> {
    let index = unique(model, name)?;
    (model.nodes.get(index)?.parent == Some(parent)).then_some(index)
}
