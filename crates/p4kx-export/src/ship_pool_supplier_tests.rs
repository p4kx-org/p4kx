// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_extraction::{
    FieldPath, Filter, PhysicalSourceKind, SourceLocation, SourceUseDescription, SourceUseRole,
};
use p4kx_testkit::TestEntry;
use rayon::ThreadPoolBuilder;

use super::{TestResult, fixture, ship_pool_test_input};
use crate::ship_base::ShipBaseOptions;

const XML: &[u8] =
    br#"<Loadout><Items><Item portName="slot" itemName="Missing"/></Items></Loadout>"#;
const INCLUDE: &[u8] =
    br#"<Loadout><Loadouts><Include loadout="synthetic/shared.xml"/></Loadouts></Loadout>"#;

#[test]
fn cached_xml_supplier_file_retains_the_current_ship_request() -> TestResult {
    let entry = TestEntry::stored(fixture::PATH, XML);
    ship_pool_test_input::with_input(&fixture::database(), vec![entry], |archive, _, _, _| {
        let pool = ThreadPoolBuilder::new().num_threads(1).build()?;
        let mut options = ShipBaseOptions::new(UNIX_EPOCH);
        let fleet = pool.install(|| crate::build_ship_base(archive, &options))?;
        assert_eq!(fleet.ships().len(), 2, "both ships request the same XML");
        let (ship, cached) = fleet
            .rows_with_evidence()
            .find(|(_, evidence)| evidence.record_index() == 1)
            .ok_or("second XML caller")?;
        let filter = Filter::new(&ship.record_path);
        options.filter = Some(&filter);
        let isolated = pool.install(|| crate::build_ship_base(archive, &options))?;
        assert_eq!(
            isolated.ships(),
            std::slice::from_ref(ship),
            "same placement"
        );
        let (_, fresh) = isolated
            .rows_with_evidence()
            .next()
            .ok_or("isolated caller")?;
        let path = FieldPath::parse("/loadout/0/suppliedBy/file")?;
        let file = fresh
            .field_origins()
            .get(&path)
            .ok_or("XML supplier file")?;
        let owner = u64::from(cached.record_index());
        assert!(
            isolated.provenance()?.iter_uses().any(|used| {
                used.role() == SourceUseRole::Payload
                    && file.source_uses_refs().contains(used.id())
                    && authored_request(used.location(), owner)
            }),
            "the isolated ship supplies its own authored XML path"
        );
        assert_eq!(
            cached.field_origins().get(&path),
            Some(file),
            "sharing the XML cannot introduce the first ship's request"
        );
        Ok(())
    })
}

#[test]
fn shared_xml_supplier_file_retains_the_winning_include() -> TestResult {
    const ROOT: &[u8] = br#"<Loadout><Loadouts>
        <Include loadout="synthetic/shared.xml"/>
        <Include loadout="synthetic/second.xml"/>
    </Loadouts></Loadout>"#;
    const SECOND: &str = "Data/synthetic/second.xml";
    let database = fixture::with_selectors(["synthetic/root.xml"; 2]);
    let entries = vec![
        TestEntry::stored("Data/synthetic/root.xml", ROOT),
        TestEntry::stored(SECOND, INCLUDE),
        TestEntry::stored(fixture::PATH, XML),
    ];
    ship_pool_test_input::with_input(&database, entries, |archive, _, _, _| {
        let options = ShipBaseOptions::new(UNIX_EPOCH);
        let fleet = crate::build_ship_base(archive, &options)?;
        let uses = fleet.provenance()?;
        let parent = uses
            .iter_sources()
            .find(|source| {
                matches!(
                    source.kind(),
                    PhysicalSourceKind::ArchiveEntry(entry)
                        if entry.path().value().is_some_and(|path| path == SECOND)
                )
            })
            .ok_or("winning Include parent")?;
        assert_eq!(fleet.ships().len(), 2, "both ships include the shared XML");
        let path = FieldPath::parse("/loadout/0/suppliedBy/file")?;
        for (_, row) in fleet.rows_with_evidence() {
            let file = row.field_origins().get(&path).ok_or("XML supplier file")?;
            let payloads = uses.iter_uses().filter(|used| {
                used.role() == SourceUseRole::Payload
                    && file.source_uses_refs().contains(used.id())
                    && matches!(
                        used.location(),
                        SourceLocation::Subresource { namespace, field, .. }
                            if namespace == "xml" && field == "@loadout"
                    )
            });
            assert!(
                payloads.map(SourceUseDescription::source).eq([parent.id()]),
                "only the winning parent supplies the authored Include path"
            );
        }
        Ok(())
    })
}

fn authored_request(location: &SourceLocation, owner: u64) -> bool {
    matches!(
        location,
        SourceLocation::Subresource { namespace, indices, field }
            if namespace == "dataforgeValue" && indices.first() == Some(&owner)
                && field == "$value"
    )
}

#[test]
fn cached_xml_alias_keeps_the_request_that_supplies_the_emitted_spelling() -> TestResult {
    let database = fixture::with_selectors([fixture::SELECTOR, "synthetic/Shared.xml"]);
    let entry = TestEntry::stored(fixture::PATH, XML);
    ship_pool_test_input::with_input(&database, vec![entry], |archive, _, _, _| {
        let pool = ThreadPoolBuilder::new().num_threads(1).build()?;
        let options = ShipBaseOptions::new(UNIX_EPOCH);
        let fleet = pool.install(|| crate::build_ship_base(archive, &options))?;
        let (ship, cached) = fleet
            .rows_with_evidence()
            .find(|(_, evidence)| evidence.record_index() == 1)
            .ok_or("alias caller")?;
        let supplier = ship
            .loadout
            .first()
            .and_then(|port| port.supplied_by.as_ref())
            .ok_or("selected XML supplier")?;
        assert!(supplier.file.ends_with("shared.xml"), "original spelling");
        let path = FieldPath::parse("/loadout/0/suppliedBy/file")?;
        let file = cached
            .field_origins()
            .get(&path)
            .ok_or("XML supplier file")?;
        let uses = fleet.provenance()?;
        for (role, owner) in [(SourceUseRole::Payload, 0), (SourceUseRole::Selector, 1)] {
            assert!(
                uses.iter_uses().any(|used| {
                    used.role() == role
                        && file.source_uses_refs().contains(used.id())
                        && authored_request(used.location(), owner)
                }),
                "the original request supplies the spelling and the alias selects it"
            );
        }
        Ok(())
    })
}
