// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::{self, Write as _};
use std::path::Path;

use p4kx_extraction::{Archive, ArchiveWatch};
use serde_json::{Value, json};

use super::ReducedError;
use super::jump_inventory::{self, JumpInventory};
use super::jump_point_configuration;
use super::plan;
use super::selected_tables::{SelectedTables, is_staged_dataset};
use crate::catalog_queries::starmap::{self, JumpInventorySnapshot};
use crate::catalog_queries::{CatalogLanguageSelection, CatalogQuerySession};
use crate::catalog_read::loose_archive_path;
use crate::catalog_rows::staged::{StagedCatalogRows, StagedCatalogTable};
use crate::catalog_table::DatasetAvailability;
use crate::{HealthText, StarmapTraversalBudget};

#[path = "../../tests/catalog_schema/sdk_jump_inventory_fixture.rs"]
mod fixture;

use self::fixture::Fixture;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[test]
fn jump_inventory_retains_order_markers_and_physical_occurrences() -> TestResult {
    let (scratch, archive) = fixture::open_fixture(Fixture::Complete)?;
    let original = starmap::read_jump_inventory(&archive, StarmapTraversalBudget::new(), None)?;
    let reduced = stage(&original, scratch.path())?;
    let endpoints = serde_json::to_value(reduced.endpoints)?;
    let rows = endpoints
        .get("rows")
        .and_then(Value::as_array)
        .ok_or("reduced endpoint rows")?;
    let [first, repeated, beta] = rows.as_slice() else {
        return Err("two alpha occurrences and one beta occurrence".into());
    };
    assert_eq!(
        first.pointer("/system/value"),
        Some(&json!("alpha")),
        "the first canonical system comes first"
    );
    assert_eq!(
        beta.pointer("/system/value"),
        Some(&json!("beta")),
        "the second system follows repeated alpha placements"
    );
    assert_eq!(
        first.pointer("/starmapRecordGuid/value"),
        repeated.pointer("/starmapRecordGuid/value"),
        "repeated occurrences refer to the same Starmap Record"
    );
    assert_ne!(
        first.pointer("/instanceId/value"),
        repeated.pointer("/instanceId/value"),
        "repeated occurrences retain distinct Child routes"
    );
    for (row, endpoint) in rows.iter().zip(&original.endpoints) {
        assert_matches_endpoint(row, &serde_json::to_value(endpoint)?)?;
    }
    assert_eq!(
        serde_json::to_value(reduced.connections)?,
        json!({"availability": "absent", "rows": []}),
        "a surveyed empty relationship table remains present"
    );
    Ok(())
}

fn assert_matches_endpoint(reduced: &Value, original: &Value) -> TestResult {
    for pointer in [
        "/instanceId",
        "/system",
        "/starmapRecordGuid",
        "/starmapRecordIndex",
        "/starmapType",
        "/worldPosition",
        "/targetPath",
        "/declaredPartner",
        "/gate/value/marker",
        "/gate/value/entities/0/cryGuid",
        "/gate/value/entities/0/operatingEntity",
        "/gate/value/entities/0/operatingConfigurations",
    ] {
        let picked = reduced.pointer(pointer).ok_or("selected endpoint cell")?;
        let source = original.pointer(pointer).ok_or("original endpoint cell")?;
        assert_cell(picked, source, pointer);
        assert_eq!(picked.get("value"), source.get("value"), "{pointer} value");
    }
    let reduced_candidates = reduced
        .get("targetCandidates")
        .ok_or("selected candidate cell")?;
    let original_candidates = original
        .get("targetCandidates")
        .ok_or("canonical candidate cell")?;
    assert_cell(reduced_candidates, original_candidates, "targetCandidates");
    assert_candidate_entries(
        reduced_candidates.get("value"),
        original_candidates.get("value"),
    )?;
    let operator = reduced
        .pointer("/gate/value/entities/0")
        .ok_or("gate entity")?;
    let owner = operator
        .pointer("/operatingEntity/value/ownerRecordIndex")
        .ok_or("operating owner")?;
    assert_eq!(
        operator.pointer("/operatingConfigurations/value"),
        Some(&json!([{"ownerRecordIndex":owner, "componentOrdinal":0}])),
        "the physical configuration can be joined from every occurrence"
    );
    for field in ["container", "localPosition", "worldRotation"] {
        assert!(
            reduced.get(field).is_none(),
            "{field} is outside the selection"
        );
    }
    Ok(())
}

fn assert_candidate_entries(reduced: Option<&Value>, original: Option<&Value>) -> TestResult {
    let expected = original
        .and_then(Value::as_array)
        .ok_or("original ordered candidates")?;
    let actual = reduced
        .and_then(Value::as_array)
        .ok_or("reduced ordered candidates")?;
    assert_eq!(actual.len(), expected.len(), "candidate counts match");
    for (picked, source) in actual.iter().zip(expected) {
        assert_cell(picked, source, "target candidate");
        let exact_index = source
            .pointer("/value/entryIndex")
            .ok_or("physical candidate Entry")?;
        assert_eq!(
            picked.get("value"),
            Some(&json!({"entryIndex": exact_index})),
            "the reduced target identifies the same Entry without a provenance arena"
        );
    }
    Ok(())
}

fn assert_cell(reduced: &Value, original: &Value, label: &str) {
    for field in ["state", "containsEncryptedSource"] {
        assert_eq!(
            reduced.get(field),
            original.get(field),
            "{label} preserves {field}"
        );
    }
    assert_eq!(
        reduced.as_object().map(serde_json::Map::len),
        Some(3),
        "{label} keeps only the three selected cell keys"
    );
}

#[test]
fn jump_inventory_distinguishes_empty_and_incomplete_source_scopes() -> TestResult {
    for (layout, expected) in [
        (Fixture::NoRoots, "absent"),
        (Fixture::NoEndpoints, "available"),
    ] {
        let (scratch, archive) = fixture::open_fixture(layout)?;
        let original = starmap::read_jump_inventory(&archive, StarmapTraversalBudget::new(), None)?;
        let reduced = stage(&original, scratch.path())?;
        assert_eq!(
            serde_json::to_value(reduced.endpoints)?,
            json!({"availability": expected, "rows": []}),
            "the endpoint table preserves source availability at zero rows"
        );
    }

    let (scratch, archive) = fixture::open_fixture(Fixture::LocalEndpoint)?;
    let original = starmap::read_jump_inventory(&archive, StarmapTraversalBudget::new(), None)?;
    let reduced = stage(&original, scratch.path())?;
    let value = serde_json::to_value(reduced.endpoints)?;
    for field in ["targetPath", "targetCandidates", "declaredPartner", "gate"] {
        assert_eq!(
            value.pointer(&format!("/rows/2/{field}/state")),
            Some(&json!("absent")),
            "a local endpoint has no authored {field}"
        );
    }

    for layout in [
        Fixture::UnreadableBeta,
        Fixture::DuplicateTarget,
        Fixture::UnreadableRecordType,
        Fixture::ExternalNameMissing,
        Fixture::ExternalNameEmpty,
        Fixture::MissingMetadata,
    ] {
        let (scratch, archive) = fixture::open_fixture(layout)?;
        assert_unavailable(&archive, scratch.path())?;
    }
    let (scratch, archive) = fixture::open_recovered()?;
    assert_unavailable(&archive, scratch.path())
}

fn assert_unavailable(archive: &Archive, scratch: &Path) -> TestResult {
    let original = starmap::read_jump_inventory(archive, StarmapTraversalBudget::new(), None)?;
    assert!(
        matches!(
            stage(&original, scratch),
            Err(ReducedError::IncompleteScope(
                jump_inventory::ENDPOINTS | jump_inventory::CONNECTIONS
            ))
        ),
        "a partial survey cannot certify an empty relationship table"
    );
    Ok(())
}

fn stage(snapshot: &JumpInventorySnapshot, scratch: &Path) -> Result<JumpInventory, ReducedError> {
    jump_inventory::stage(snapshot, None, scratch, None)
}

pub(super) fn render_pair(scratch: &Path, jumps: JumpInventory) -> TestResult<Value> {
    let mut staged = SelectedTables::default();
    staged.jumps(jumps)?;
    for path in plan::SELECTION {
        if !is_staged_dataset(path)
            || [jump_inventory::ENDPOINTS, jump_inventory::CONNECTIONS].contains(&path)
        {
            continue;
        }
        if path.contains('.') {
            staged.table(path, StagedCatalogTable::empty(DatasetAvailability::Absent))?;
        } else {
            staged.sequence(
                path,
                StagedCatalogRows::new(scratch, None).finish_sequence()?,
            )?;
        }
    }
    let tables = staged.finish()?;
    let wire = serde_json::to_value(&tables)?;
    assert!(tables.take_spool_failure().is_none());
    Ok(wire)
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_jump_operator_links_resolve_to_reduced_configuration_rows() -> TestResult {
    let archive = Archive::open(p4kx_testkit::real_archive_path()?)?;
    let watch = ArchiveWatch::new(&archive);
    let scratch = tempfile::tempdir()?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    let sizes = serde_json::to_value(jump_point_configuration::collect(
        &parsed,
        scratch.path(),
        None,
    )?)?;
    let configurations = sizes
        .get("rows")
        .and_then(Value::as_array)
        .ok_or("configurations")?;
    let inventory =
        parsed.read_starmap_placement_inventory(&[], StarmapTraversalBudget::new(), None)?;
    let expected = inventory.verified_missing_jump_targets.clone();
    let staged = jump_inventory::stage(
        &inventory.jumps,
        inventory.verified_missing_jump_targets,
        scratch.path(),
        None,
    )?;
    let wire = render_pair(scratch.path(), staged)?;
    check_missing_targets(&wire, expected)?;
    let endpoints = wire
        .pointer("/placements/jumpEndpoints/rows")
        .and_then(Value::as_array)
        .ok_or("endpoints")?;
    let mut verified = 0;
    for endpoint in endpoints {
        let Some(entities) = endpoint
            .pointer("/gate/value/entities")
            .and_then(Value::as_array)
        else {
            continue;
        };
        for entity in entities {
            verified += check_operator(entity, configurations)?;
        }
    }
    watch.check()?;
    assert!(verified > 0, "expected a size-bearing jump operator");
    writeln!(
        io::stdout().lock(),
        "build={} systems={} endpoints={} sizedLinks={verified} connections={} incompletePartners={}",
        archive.build().ok_or("Archive build")?.change_number(),
        inventory.jumps.coverage.systems,
        endpoints.len(),
        inventory.jumps.connections.rows().len(),
        inventory.jumps.coverage.incomplete_partner_occurrences
    )?;
    Ok(())
}

fn check_missing_targets(wire: &Value, expected: Option<Vec<HealthText>>) -> TestResult {
    let endpoints = wire.pointer("/placements/jumpEndpoints/diagnostic");
    let connections = wire.pointer("/projections/jumpConnections/diagnostic");
    assert_eq!(endpoints, connections, "both tables report the same survey");
    let Some(mut declared) = expected else {
        assert!(endpoints.is_none(), "no missing targets were verified");
        return Ok(());
    };
    let diagnostic = endpoints.ok_or("missing jump diagnostic")?;
    assert_eq!(diagnostic.get("occurrences"), Some(&json!(declared.len())));
    let paths = diagnostic.get("missingContainerPaths");
    if declared.iter().all(|path| loose_archive_path::valid(path)) {
        declared.sort_unstable();
        assert_eq!(
            paths,
            Some(&serde_json::to_value(declared)?),
            "all original paths"
        );
    } else {
        assert!(paths.is_none(), "unsafe paths require a count alone");
    }
    writeln!(io::stdout().lock(), "jump diagnostic {diagnostic}")?;
    Ok(())
}

fn check_operator(entity: &Value, configurations: &[Value]) -> TestResult<usize> {
    let guid = entity
        .pointer("/operatingEntity/value/ownerGuid")
        .ok_or("owner GUID")?;
    let targets = entity
        .pointer("/operatingConfigurations/value")
        .and_then(Value::as_array)
        .ok_or("operator bindings")?;
    let mut sized = 0;
    for target in targets {
        let mut matches = configurations.iter().filter(|row| {
            row.pointer("/ownerGuid/value") == Some(guid)
                && row.pointer("/ownerRecordIndex/value") == target.get("ownerRecordIndex")
                && row.pointer("/componentOrdinal/value") == target.get("componentOrdinal")
        });
        let row = matches.next().ok_or("operator configuration missing")?;
        assert!(matches.next().is_none(), "operator configuration is unique");
        sized += usize::from(
            row.pointer("/largestShipSizeCode/value")
                .is_some_and(Value::is_string),
        );
    }
    Ok(sized)
}
