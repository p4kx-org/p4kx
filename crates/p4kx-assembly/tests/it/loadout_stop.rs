// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Stopping the resolution of a Loadout from outside.

use std::error::Error;
use std::sync::atomic::{AtomicUsize, Ordering};

use p4kx_assembly::{ChangeError, EntityNode, LoadoutChanges, LoadoutError, LoadoutResolver};
use p4kx_dataforge::DataForge;
use p4kx_testkit::{TestEntity, TestPort};

use crate::loadout_changes::{database, entities};

type TestResult = Result<(), Box<dyn Error>>;

fn resolve(
    changes: &LoadoutChanges,
    stop: &(dyn Fn() -> bool + Sync),
) -> Result<EntityNode, Box<dyn Error>> {
    let bytes = database(&entities()).build();
    let forge = DataForge::open(&bytes)?;
    let mut resolver = LoadoutResolver::new(&forge).with_stop(stop);
    let ship = resolver.entities().find("TEST_Ship")?;
    Ok(resolver.resolve_with(&ship, changes)?)
}

fn is_cancelled(outcome: Result<EntityNode, Box<dyn Error>>) -> bool {
    outcome.is_err_and(|error| {
        matches!(
            error.downcast_ref::<ChangeError>(),
            Some(ChangeError::Cancelled)
        )
    })
}

#[test]
fn a_default_walk_stopped_between_ports_cannot_return_a_partial_tree() -> TestResult {
    let mut entity = TestEntity::new(1, "TEST_Wide", "entities/wide.xml");
    for index in 0..64 {
        entity = entity.port(TestPort::new(format!("slot{index}")));
    }
    let bytes = database(&[entity]).build();
    let forge = DataForge::open(&bytes)?;
    let ship = forge.record(0).ok_or("missing wide owner")?;
    let polls = AtomicUsize::new(0);
    let stop = || polls.fetch_add(1, Ordering::Relaxed) == 12;
    let mut resolver = LoadoutResolver::new(&forge).with_stop(&stop);
    assert!(
        matches!(
            resolver.resolve(&ship),
            Err(LoadoutError::ObservationStopped)
        ),
        "a single stop between ports discards the partial owner"
    );
    Ok(())
}

#[test]
fn a_single_stop_during_prefetch_cancels_the_owner() -> TestResult {
    let bytes = database(&entities()).build();
    let forge = DataForge::open(&bytes)?;
    let polls = AtomicUsize::new(0);
    let stop = || polls.fetch_add(1, Ordering::Relaxed) == 1;
    let mut resolver = LoadoutResolver::new(&forge).with_stop(&stop);
    let ship = resolver.entities().find("TEST_Ship")?;
    assert!(matches!(
        resolver.resolve(&ship),
        Err(LoadoutError::ObservationStopped)
    ));
    Ok(())
}

#[test]
fn a_single_stop_while_resolving_xml_discards_the_tree() -> TestResult {
    use crate::loadout_cache_shared_support::{Files, ROOT};

    let bytes = database(&entities()).build();
    let forge = DataForge::open(&bytes)?;
    let xml = br#"<Loadout><Items><Item portName="mount"/></Items></Loadout>"#;
    let files = Files {
        documents: [(ROOT.to_owned(), xml.to_vec())].into(),
        reads: AtomicUsize::new(0),
    };
    let polls = AtomicUsize::new(0);
    let stop = || polls.fetch_add(1, Ordering::Relaxed) == 0;
    let mut resolver = LoadoutResolver::new(&forge)
        .with_files(&files)
        .with_stop(&stop);
    assert!(matches!(
        resolver.resolve_file(ROOT),
        Err(LoadoutError::ObservationStopped)
    ));
    assert_eq!(resolver.resolve_file(ROOT)?.ports().len(), 1);
    Ok(())
}

#[test]
fn a_resolution_that_is_not_stopped_completes() -> TestResult {
    let tree = resolve(&LoadoutChanges::new(), &|| false)?;
    assert_eq!(tree.class_name(), "TEST_Ship");
    assert!(tree.walk().len() > 3, "the ports are resolved");
    Ok(())
}

#[test]
fn a_stopped_resolution_is_cancelled_without_changes() {
    assert!(is_cancelled(resolve(&LoadoutChanges::new(), &|| true)));
}

#[test]
fn a_stopped_resolution_is_cancelled_with_changes() {
    let changes = LoadoutChanges::new().exclude("weapon_b");
    assert!(is_cancelled(resolve(&changes, &|| true)));
}

#[test]
fn a_resolution_stopped_while_it_runs_is_cancelled() {
    let polls = AtomicUsize::new(0);
    let stop = || polls.fetch_add(1, Ordering::Relaxed) >= 2;
    assert!(is_cancelled(resolve(&LoadoutChanges::new(), &stop)));
    assert!(polls.load(Ordering::Relaxed) >= 3, "polled while building");
}
