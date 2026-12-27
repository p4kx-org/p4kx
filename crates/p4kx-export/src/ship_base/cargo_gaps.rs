// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{EntityNode, LoadoutEntry, LoadoutError};

use crate::catalog_v3::cargo_source;

/// Resolver gaps affecting measured mounts or the absence of grids.
#[derive(Default)]
pub(super) struct CargoGaps {
    pub(super) unresolved_loadout: bool,
    pub(super) incomplete_mounts: bool,
    pub(super) may_hide_grid: bool,
}

impl CargoGaps {
    pub(super) fn assess(root: &EntityNode, entries: &[LoadoutEntry<'_>]) -> Self {
        let mut gaps = Self::default();
        gaps.observe(root);
        for entry in entries {
            if let Some(node) = entry.entity() {
                gaps.observe(node);
            } else {
                gaps.unresolved_loadout = true;
                gaps.incomplete_mounts |= declared_cargo_port(entry);
                // The walk already covers the repeated ancestor and its other branches.
                gaps.may_hide_grid |= entry.leaf_cycle_ancestor().is_none_or(unresolved);
            }
        }
        gaps
    }

    fn observe(&mut self, node: &EntityNode) {
        if !unresolved(node) {
            return;
        }
        self.unresolved_loadout = true;
        self.incomplete_mounts = true;
        // Vehicle XML contributes empty ports. Loadouts and Record defaults supply attachments.
        self.may_hide_grid |= !node.notes().is_empty()
            || node.issues().iter().any(|issue| {
                !matches!(
                    issue,
                    LoadoutError::VehicleImplementation { .. }
                        | LoadoutError::MissingVehicleImplementation { .. }
                )
            });
    }
}

pub(super) fn unresolved(node: &EntityNode) -> bool {
    !node.issues().is_empty() || !node.notes().is_empty()
}

fn declared_cargo_port(entry: &LoadoutEntry<'_>) -> bool {
    entry.port().constraints().is_some_and(|constraints| {
        constraints.types().iter().any(|kind| {
            cargo_source::is_grid(kind.name()) || kind.name().eq_ignore_ascii_case("Cargo")
        })
    })
}
