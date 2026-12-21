// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::{MaterialLibrary, Model};

use super::slots;

const SHARED_SLOTS: std::ops::RangeInclusive<u16> = 1..=27;
const ROOT: &str = r"objects\spaceships\ships\aegs\javelin\interior\";
const BASE: &str = "objects/spaceships/ships/aegs/javelin/interior/aegs_javelin";
const GAUNTLET: &str = "objects/spaceships/ships/aegs/javelin/interior/aegs_javelin_gauntlet";

/// The cargo and hangar variants share the numbered panel, trim and decal slots of their bases.
pub(super) fn sibling(key: &str) -> Option<&'static str> {
    match key.strip_prefix(ROOT)? {
        "aegs_javelin_hangar" | "javelin_blockout1" => Some(BASE),
        "aegs_javelin_gauntlet_hangar" => Some(GAUNTLET),
        _ => None,
    }
}

pub(super) fn compatible(key: &str, entry: &str, model: &Model, library: &MaterialLibrary) -> bool {
    let entry = crate::build::file_key(entry);
    let Some(path) = entry.strip_prefix(ROOT) else {
        return false;
    };
    let Some((folder, file)) = path.rsplit_once('\\') else {
        return false;
    };
    let named = |id, name| {
        library
            .material(id)
            .is_some_and(|m| m.name.eq_ignore_ascii_case(name))
    };
    let wall = folder == r"top_deck\torpedo_room"
        && matches!(
            file,
            "aegs_torpedo_rm_wall_a.cgf" | "aegs_torpedo_rm_wall_b.cgf"
        );
    if library.single || !named(1, "base_grey_panels") || !named(2, "base_grey_trims") {
        return false;
    }
    if key.ends_with(r"\javelin_blockout1") {
        return wall && named(4, "dark_grey_panels") && slots::used(model).all(|id| id == 4);
    }
    let expected = if key.ends_with(r"\aegs_javelin_hangar") {
        "cargo"
    } else {
        "hangar"
    };
    (folder == expected || folder == "elevator")
        && slots::used(model).all(|id| {
            SHARED_SLOTS.contains(&id)
                && !library.is_empty_slot(id)
                && library.material(id).is_some()
        })
}
