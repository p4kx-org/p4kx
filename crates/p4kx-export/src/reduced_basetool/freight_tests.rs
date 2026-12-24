// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::SourceValueState;

use super::super::cargo_grids::{Capacity, GridFacts};
use super::super::cargo_placements::InstalledGrid;
use super::super::cell::Cell;
use super::super::component::ComponentKey;
use super::{CanonicalCargo, Mount, Volumes};
use crate::catalog_queries::equipment::CapacityStatus;
use crate::catalog_v3::resource_network_placements::LoadoutPosition;
use crate::guid_text::CatalogGuid;
use crate::ship_base::CargoPurpose;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
fn missing_flag_and_same_guid_at_wrong_physical_owner_do_not_certify_freight() -> TestResult {
    let attachment_guid = CatalogGuid("00000000-0000-4000-8000-000000000001".parse()?);
    let mut cargo = CanonicalCargo {
        scu: cell(Some(4.0)),
        scu_complete: true,
        grids_with_issue: cell(Some(0)),
        unresolved_loadout: false,
        mounts: vec![Mount {
            position: cell(Some(LoadoutPosition::from_port_ordinals(12, &[0, 1])?)),
            capacity_scu: cell(Some(4.0)),
            purpose: cell(Some(CargoPurpose::Freight)),
            attachment_index: Some(100),
            attachment_guid: Some(attachment_guid),
            inventory_index: Some(200),
        }],
    };
    let mount = [0, 1];
    for (record, flag, purpose, expected) in [
        (100, None, CargoPurpose::Freight, None),
        (101, Some(false), CargoPurpose::Freight, None),
        (100, Some(false), CargoPurpose::Freight, Some(4.0)),
        (100, Some(true), CargoPurpose::Mining, Some(0.0)),
        (100, Some(true), CargoPurpose::Crafting, None),
        (100, Some(true), CargoPurpose::Freight, None),
        (100, Some(false), CargoPurpose::Mining, None),
        (100, Some(false), CargoPurpose::Crafting, Some(0.0)),
    ] {
        let grid = grid_facts(attachment_guid, record, flag);
        let installed = BTreeMap::from([(
            mount.as_slice(),
            Some(InstalledGrid {
                grid: &grid,
                placement_encrypted: Some(true),
            }),
        )]);
        cargo.mounts[0].purpose = cell(Some(purpose));
        let volumes = Volumes::calculate(12, &cargo, &installed)?;
        let reduced = volumes.freight;
        assert_eq!(reduced.observed_scu, expected);
        assert_eq!(volumes.crafting.complete, expected.is_some());
        assert_eq!(volumes.mining.complete, expected.is_some());
        assert_eq!(
            reduced.scu, expected,
            "proof for Record {record} and flag {flag:?}"
        );
        assert_eq!(reduced.complete, expected.is_some());
        assert_eq!(reduced.contains_encrypted_source, Some(true));
        assert_eq!(
            cargo.scu.value,
            Some(4.0),
            "the canonical total stays intact"
        );
    }
    Ok(())
}

fn grid_facts(attachment_guid: CatalogGuid, record: u32, flag: Option<bool>) -> GridFacts {
    GridFacts {
        key: ComponentKey {
            record,
            guid: attachment_guid,
            ordinal: 4,
        },
        capacity: Some(Capacity {
            scu: cell(Some(4.0)),
            status: CapacityStatus::Available,
            inventory_record_index: Some(200),
        }),
        mining_only: cell(flag),
    }
}

#[test]
fn missing_placement_preserves_encrypted_contributors_and_forbids_plain_freight() -> TestResult {
    for (position, capacity, expected) in [
        (Some(true), None, Some(true)),
        (None, Some(true), Some(true)),
        (None, Some(false), None),
        (Some(false), Some(false), None),
    ] {
        let cargo = CanonicalCargo {
            scu: cell(Some(4.0)),
            scu_complete: true,
            grids_with_issue: cell(Some(0)),
            unresolved_loadout: false,
            mounts: vec![Mount {
                position: Cell {
                    contains_encrypted_source: position,
                    ..cell(Some(LoadoutPosition::from_port_ordinals(12, &[0])?))
                },
                capacity_scu: Cell {
                    contains_encrypted_source: capacity,
                    ..cell(Some(4.0))
                },
                purpose: cell(Some(CargoPurpose::Freight)),
                attachment_index: None,
                attachment_guid: None,
                inventory_index: None,
            }],
        };
        let freight = Volumes::calculate(12, &cargo, &BTreeMap::new())?.freight;
        assert_eq!(freight.contains_encrypted_source, expected);
        assert!(!freight.complete, "the route cannot be joined to a grid");
        assert_eq!(freight.scu, None);
    }
    Ok(())
}

fn cell<T>(value: Option<T>) -> Cell<T> {
    Cell {
        state: if value.is_some() {
            SourceValueState::Present
        } else {
            SourceValueState::Absent
        },
        value,
        contains_encrypted_source: Some(false),
    }
}

fn bench() -> TestResult<Mount> {
    Ok(Mount {
        position: cell(Some(LoadoutPosition::from_port_ordinals(12, &[1, 0])?)),
        capacity_scu: cell(Some(2.0)),
        purpose: cell(Some(CargoPurpose::Crafting)),
        attachment_index: Some(101),
        attachment_guid: Some(CatalogGuid("00000000-0000-4000-8000-000000000002".parse()?)),
        inventory_index: Some(201),
    })
}

fn mixed_cargo() -> TestResult<CanonicalCargo> {
    let guid = CatalogGuid("00000000-0000-4000-8000-000000000001".parse()?);
    Ok(CanonicalCargo {
        scu: cell(Some(14.0)),
        scu_complete: true,
        grids_with_issue: cell(Some(0)),
        unresolved_loadout: false,
        mounts: vec![
            Mount {
                position: cell(Some(LoadoutPosition::from_port_ordinals(12, &[0])?)),
                capacity_scu: cell(Some(12.0)),
                purpose: cell(Some(CargoPurpose::Freight)),
                attachment_index: Some(100),
                attachment_guid: Some(guid),
                inventory_index: Some(200),
            },
            bench()?,
        ],
    })
}

#[test]
fn freight_and_unplaced_workbench_keep_separate_volumes_and_markers() -> TestResult {
    let mut cargo = mixed_cargo()?;
    let attachment = cargo.mounts[0].attachment_guid.ok_or("freight grid")?;
    let mut grid = grid_facts(attachment, 100, Some(false));
    grid.capacity.as_mut().ok_or("grid capacity")?.scu = cell(Some(12.0));
    let route = [0];
    let installed = BTreeMap::from([(
        route.as_slice(),
        Some(InstalledGrid {
            grid: &grid,
            placement_encrypted: Some(false),
        }),
    )]);
    for marker in [Some(false), Some(true), None] {
        cargo.mounts[1].purpose.contains_encrypted_source = marker;
        let volumes = Volumes::calculate(12, &cargo, &installed)?;
        assert_eq!(cargo.scu.value, Some(14.0), "installed capacity");
        for (role, amount, autoload) in [
            (volumes.freight, 12.0, true),
            (volumes.crafting, 2.0, false),
            (volumes.mining, 0.0, false),
        ] {
            assert_eq!(role.observed_scu, Some(amount), "observed volume");
            assert_eq!(role.scu, Some(amount), "verified volume");
            assert!(role.complete, "both mounts identified");
            assert_eq!(role.auto_load_eligible, autoload, "only ordinary freight");
            assert_eq!(
                role.contains_encrypted_source, marker,
                "preserve the bench evidence"
            );
        }
    }
    cargo.scu_complete = false;
    let volumes = Volumes::calculate(12, &cargo, &installed)?;
    assert_eq!(volumes.crafting.observed_scu, Some(2.0), "observed storage");
    assert!(
        !volumes.crafting.complete && volumes.crafting.scu.is_none(),
        "unresolved ship"
    );
    Ok(())
}

#[test]
fn only_identified_crafting_storage_can_omit_a_placement() -> TestResult {
    let mut cargo = mixed_cargo()?;
    cargo.mounts.remove(0);
    cargo.scu = cell(Some(2.0));
    let route = [1, 0];
    let ambiguous = BTreeMap::from([(route.as_slice(), None)]);
    assert_unknown(Volumes::calculate(12, &cargo, &ambiguous)?);
    let absent = BTreeMap::new();
    for mount in [
        Mount {
            attachment_index: None,
            ..bench()?
        },
        Mount {
            attachment_guid: None,
            ..bench()?
        },
        Mount {
            inventory_index: None,
            ..bench()?
        },
        Mount {
            purpose: cell(None),
            ..bench()?
        },
        Mount {
            purpose: cell(Some(CargoPurpose::Mining)),
            ..bench()?
        },
        Mount {
            purpose: cell(Some(CargoPurpose::Freight)),
            ..bench()?
        },
        Mount {
            capacity_scu: cell(None),
            ..bench()?
        },
        Mount {
            capacity_scu: cell(Some(f64::NAN)),
            ..bench()?
        },
        Mount {
            capacity_scu: cell(Some(-1.0)),
            ..bench()?
        },
        Mount {
            position: cell(None),
            ..bench()?
        },
    ] {
        cargo.mounts[0] = mount;
        assert_unknown(Volumes::calculate(12, &cargo, &absent)?);
    }
    Ok(())
}

fn assert_unknown(volumes: Volumes) {
    for role in [volumes.freight, volumes.crafting, volumes.mining] {
        assert!(!role.complete, "ambiguous mount");
        assert_eq!(role.scu, None, "no verified volume");
        assert_eq!(role.observed_scu, None, "no trustworthy split");
    }
}
