// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_export::catalog_queries::starmap::{InventoryRoute, LocationInventory};
use p4kx_extraction::Guid;

use super::location_inventories::fixture;

type TestResult = Result<(), Box<dyn Error>>;

fn location(owner: &LocationInventory<'_>, ordinal: usize) -> Result<Guid, Box<dyn Error>> {
    let link = owner
        .locations()
        .value()
        .and_then(|slots| slots.get(ordinal))
        .and_then(|slot| slot.value())
        .and_then(|row| row.location().value())
        .ok_or("expected a readable registration")?;
    Ok(link
        .guid()
        .into_value()
        .ok_or("expected a registration GUID")?)
}

#[test]
fn follows_explicit_chains_and_retains_repeated_slots() -> TestResult {
    let database = fixture::database(&[1, 2, 1, 3], &[(1, 2), (2, 3), (1, 2)]);
    fixture::with_owner(database, |owner| -> TestResult {
        let start = location(owner, 0)?;
        let end = location(owner, 3)?;
        let index = owner.location_index();
        assert!(index.registration_slots(start).eq([0, 2]));
        assert!(index.redirect_slots(start).eq([0, 2]));
        let InventoryRoute::Redirected { destination, hops } = index.resolve(start) else {
            return Err("expected the explicit destination".into());
        };
        assert_eq!(destination.guid().into_value(), Some(end));
        assert_eq!(hops, 2);
        assert!(matches!(index.resolve(end), InventoryRoute::NoRedirect));
        assert!(matches!(
            index.resolve(Guid::default()),
            InventoryRoute::NotRegistered(_)
        ));
        Ok(())
    })?
}

#[test]
fn keeps_conflicting_and_cyclic_routes_local_to_their_paths() -> TestResult {
    let database = fixture::database(
        &[1, 2, 3, 4, 5, 6],
        &[(1, 2), (2, 3), (2, 4), (3, 4), (4, 3), (5, 5)],
    );
    fixture::with_owner(database, |owner| -> TestResult {
        let index = owner.location_index();
        let conflict = location(owner, 1)?;
        assert!(
            matches!(index.resolve(location(owner, 0)?), InventoryRoute::Conflict(at) if at == conflict)
        );
        for ordinal in [2, 3, 4] {
            let start = location(owner, ordinal)?;
            assert!(matches!(index.resolve(start), InventoryRoute::Cycle(at) if at == start));
        }
        assert!(matches!(
            index.resolve(location(owner, 5)?),
            InventoryRoute::NoRedirect
        ));
        Ok(())
    })?
}

#[test]
fn a_dangling_destination_cannot_become_a_storage_identity() -> TestResult {
    fixture::with_owner(
        fixture::database(&[1, 2], &[(1, 99)]),
        |owner| -> TestResult {
            let index = owner.location_index();
            assert!(matches!(
                index.resolve(location(owner, 0)?),
                InventoryRoute::Incomplete(_)
            ));
            assert!(matches!(
                index.resolve(location(owner, 1)?),
                InventoryRoute::NoRedirect
            ));
            Ok(())
        },
    )?
}
