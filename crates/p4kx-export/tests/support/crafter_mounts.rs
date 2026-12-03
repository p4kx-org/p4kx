// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, BTreeSet};
use std::num::TryFromIntError;

use p4kx_export::catalog_queries::equipment::LoadoutPort;

pub(super) type Mounts = BTreeMap<u32, Vec<Vec<u32>>>;

pub(super) fn station_routes(
    ports: &[LoadoutPort],
    stations: &BTreeSet<u32>,
) -> Result<Mounts, TryFromIntError> {
    let mut mounts = Mounts::new();
    let mut route = Vec::new();
    let mut stack = vec![ports.iter().enumerate()];
    while let Some(children) = stack.last_mut() {
        let Some((ordinal, port)) = children.next() else {
            stack.pop();
            route.pop();
            continue;
        };
        route.push(u32::try_from(ordinal)?);
        if port.unresolved().is_none()
            && let Some(target) = port
                .source_constraints()
                .attachment()
                .and_then(|item| item.target_record_index().value())
            && stations.contains(target)
        {
            mounts.entry(*target).or_default().push(route.clone());
        }
        stack.push(port.ports().iter().enumerate());
    }
    Ok(mounts)
}
