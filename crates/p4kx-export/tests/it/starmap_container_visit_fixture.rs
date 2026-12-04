// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::starmap::{ContainerPlacementEvent, ContainerPlacementRootVisit};
use p4kx_testkit::{TestElement, TestEntry};
use serde_json::{Value, json};

use super::super::{ROOT, TILE, child, packed};
use crate::health_origin_fixture::{self as fixture, Fixture, Input, TestResult};
use crate::sdk_fixture_catalogs::assert_marker_inventory;

pub(super) const SECOND: &str = r"Data\ObjectContainers\PU\system\zeta\zetasystem.socpak";
const MISSING: &str = r"Data\ObjectContainers\PU\alpha\unavailable.socpak";

#[derive(Default)]
pub(super) struct Captured {
    instances: Vec<Value>,
    unresolved: Vec<Value>,
    pub(super) roots: Vec<CapturedRoot>,
}

pub(super) struct CapturedRoot {
    pub(super) entry: u32,
    pub(super) verified_missing: usize,
    pub(super) document: Value,
}

impl Captured {
    pub(super) fn observe(
        &mut self,
        event: &ContainerPlacementEvent<'_>,
    ) -> Result<(), CatalogError> {
        match event {
            ContainerPlacementEvent::Instance(row) => {
                self.instances
                    .push(serde_json::to_value(row).map_err(CatalogError::Json)?);
            }
            ContainerPlacementEvent::UnresolvedLink(row) => {
                self.unresolved
                    .push(serde_json::to_value(row).map_err(CatalogError::Json)?);
            }
            ContainerPlacementEvent::RootCompleted(root) => self.close(root),
            _ => {}
        }
        Ok(())
    }

    fn close(&mut self, root: &ContainerPlacementRootVisit) {
        assert!(
            root.coverage.is_complete(),
            "a directory-proven absence permits full coverage"
        );
        assert_eq!(
            self.instances.len(),
            root.rows.instances,
            "resolved count is root-local"
        );
        assert_eq!(
            self.unresolved.len(),
            root.rows.unresolved_links,
            "unresolved count is root-local"
        );
        assert_marker_inventory(&root.source_inventory);
        self.roots.push(CapturedRoot {
            entry: root.root_entry_index,
            verified_missing: root.coverage.verified_missing_containers,
            document: json!({
                "placements": {
                    "containerInstances": { "rows": std::mem::take(&mut self.instances) },
                    "unresolvedContainerLinks": { "rows": std::mem::take(&mut self.unresolved) },
                },
            }),
        });
    }
}

pub(super) fn source_fixture(broken_tile: bool) -> TestResult<Fixture> {
    let children = TestElement::new("ChildObjectContainers")
        .child(child(TILE, "2,0,0"))
        .child(child(TILE, "7,0,0"))
        .child(child(MISSING, "12,0,0"));
    let main = TestElement::new("ObjectContainer")
        .attribute("version", "14")
        .child(children)
        .to_xml();
    let tile = if broken_tile {
        TestEntry::stored(TILE, b"not a readable target".as_slice())
    } else {
        packed(TILE, "tile.xml", b"<ObjectContainer/>")
    };
    Fixture::open(
        &fixture::empty_database(),
        Input::Plain,
        vec![
            packed(SECOND, "zetasystem.xml", b"<ObjectContainer/>"),
            packed(ROOT, "alphasystem.xml", main.as_bytes()).encrypted(),
            tile,
        ],
    )
}

pub(super) fn shared_grid_fixture() -> TestResult<Fixture> {
    let children = TestElement::new("ChildObjectContainers")
        .child(
            child(TILE, "2,0,0")
                .attribute("locationType", "1")
                .attribute("class", "FixtureRoot"),
        )
        .child(child(MISSING, "7,0,0"));
    let main = TestElement::new("ObjectContainer").child(children).to_xml();
    let tile = br#"<ObjectContainer gridRadius="4"><PhysicsGrid/><ChildObjectContainers>
        <Child locationType="3" class="FixtureSettlement" pos="3,0,0"/>
    </ChildObjectContainers></ObjectContainer>"#;
    Fixture::open(
        &fixture::empty_database(),
        Input::Plain,
        vec![
            packed(SECOND, "zetasystem.xml", main.as_bytes()),
            packed(ROOT, "alphasystem.xml", main.as_bytes()).encrypted(),
            packed(TILE, "tile.xml", tile),
        ],
    )
}
