// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::FacilityKind;
use p4kx_export::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};

use super::{TestResult, fixture};

#[test]
fn ship_facilities_follow_a_crafter_from_room_to_guid_loadout() -> TestResult {
    let identity = |case, mounted: bool| -> TestResult<_> {
        let (_folder, archive) = fixture::archive(case)?;
        let session =
            CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
        let snapshot = session
            .parsed(None)?
            .read_ship_facility_placements(0, None)?;
        let [row] = snapshot.rows.as_slice() else {
            return Err("expected exactly one placement after changing the facility source".into());
        };
        assert_eq!(
            row.loadout_position().is_some(),
            mounted,
            "a GUID-only mount requires no class name"
        );
        assert_eq!(
            row.interior_placement().is_some(),
            !mounted,
            "the original path remains observable"
        );
        let mut facilities = row.facilities();
        let (kind, owner) = facilities.next().ok_or("missing machine")?;
        assert_eq!(kind, FacilityKind::Crafter, "same machine kind");
        assert!(
            facilities.next().is_none(),
            "a single configuration contributes"
        );
        Ok((
            owner
                .guid()
                .value()
                .copied()
                .ok_or("missing machine identity")?,
            owner
                .component_ordinal()
                .value()
                .copied()
                .ok_or("missing component ordinal")?,
        ))
    };
    assert_eq!(
        identity(fixture::Case::RoomCrafter, false)?,
        identity(fixture::Case::MountedCrafter, true)?,
        "same configuration through both sources"
    );
    Ok(())
}
