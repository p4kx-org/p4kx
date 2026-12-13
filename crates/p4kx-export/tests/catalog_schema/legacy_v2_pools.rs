// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Verify NPC pool paths and the text registry join for each embedded name.

use super::text_routes::{TextDomain, TextPresence, check_text_route};
use super::{Inventory, Result, check_shape, family_fields, released_schema};

const ROOT: &str = "/contractNpcSpawns/[]";
const NAME: &str = "/groups/[]/options/[]/embeddedName";

#[test]
fn npc_pool_names_resolve_in_the_game_text_registry() -> Result {
    let released = released_schema()?;
    let current = p4kx_export::catalog_schema();
    let inventory = Inventory::collect(&released)?;
    let mut fields = family_fields(&inventory, "contractNpcSpawns")?;
    let owner = format!("{ROOT}{NAME}");
    for field in ["givenName", "givenLastName", "givenNickName"] {
        for suffix in ["", "/key", "/en", "/de"] {
            let old = format!("{NAME}/{field}{suffix}");
            assert!(fields.remove(old.as_str()), "missing released field {old}");
        }
        check_text_route(
            &current,
            &owner,
            field,
            TextDomain::GameText,
            TextPresence::Direct,
        )?;
    }
    for field in fields {
        let path = format!("{ROOT}{field}");
        check_shape(&released, &path, &current, &path)?;
    }
    let tags = format!("{ROOT}/groups/[]/options/[]/identifierTags/[]");
    check_shape(&released, &tags, &current, &tags)?;
    Ok(())
}
