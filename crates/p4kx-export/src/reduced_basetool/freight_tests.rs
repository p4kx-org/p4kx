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
