// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::flight::{FlightController, Ifcs, Thruster};
use p4kx_export::catalog_queries::equipment::{ComponentOwner, EquipmentSnapshot};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
    ResourceFloat32,
};
use p4kx_extraction::{
    Archive, ArchiveWatch, DataForgeEntry, SourceValueState, SourcedValue, Value as Original,
};
use p4kx_testkit::{real_archive_key, real_archive_path};
use serde::Serialize;
use serde_json::Value;

use super::{
    CONTROLLER_TYPE, CONTROLLERS as CONTROLLER_ROWS, IFCS as IFCS_ROWS, IFCS_TYPE, Result,
    THRUSTER_TYPE, THRUSTERS as THRUSTER_ROWS, Trace,
};
use crate::authored_component_witness::CatalogComponentEvidence;
use crate::real_archive_verification::print_line;

#[path = "flight_sdk_witness_selection.rs"]
mod selection;
use selection::{CONTROLLERS, IFCS, THRUSTERS, WitnessCase};

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and select this test with --ignored"]
fn installed_flight_sdk_preserves_selected_original_components() -> Result {
    let archive = Archive::open_with_key(real_archive_path()?, real_archive_key().ok())?;
    let build = archive
        .build()
        .ok_or("an exact Archive Build is required")?;
    let identity = [
        build.branch(),
        build.version(),
        build.change_number(),
        build.build_id(),
    ];
    if identity.iter().any(|part| part.trim().is_empty()) {
        return Err("the Flight SDK witness requires all four Build identity fields".into());
    }
    let watch = ArchiveWatch::new(&archive);
    watch.check()?;
    let entry = DataForgeEntry::read(&archive)?;
    let original = entry.open()?;
    let selected = selection::discover(&original, &watch)?;
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?;
    let queries = session.parsed(None)?;
    let evidence = CatalogComponentEvidence::new(&archive, &entry, &original, build)?;
    check(&evidence, &queries, selected)?;
    watch.check()?;
    print_line(&format!(
        "Flight SDK source witness: {}; three selected component families",
        identity.join(" ")
    ));
    Ok(())
}

struct ComponentCells<'row, const N: usize> {
    concrete: Option<&'row str>,
    singles: [&'row SourcedValue<ResourceFloat32>; N],
}

fn check(
    evidence: &CatalogComponentEvidence<'_>,
    queries: &ParsedCatalogQueries<'_>,
    owners: [u32; 3],
) -> Result {
    let [controller, ifcs, thruster] = owners;
    queries.with_flight_controllers(
        CatalogRecordSelection::RecordIndex(controller),
        None,
        |snapshot| {
            verify_family(
                evidence,
                &snapshot,
                controller,
                CONTROLLER_ROWS,
                CONTROLLERS,
                FlightController::owner,
                |row| ComponentCells {
                    concrete: row.source().source_type().value().copied(),
                    singles: [&row.settings.fuel_warning_display_time],
                },
            )
        },
    )??;
    queries.with_ifcs(
        CatalogRecordSelection::RecordIndex(ifcs),
        None,
        |snapshot| {
            verify_family(
                evidence,
                &snapshot,
                ifcs,
                IFCS_ROWS,
                IFCS,
                Ifcs::owner,
                |row| ComponentCells {
                    concrete: row.source().source_type().value().copied(),
                    singles: [&row.limits.max_speed],
                },
            )
        },
    )??;
    queries.with_thrusters(
        CatalogRecordSelection::RecordIndex(thruster),
        None,
        |snapshot| {
            verify_family(
                evidence,
                &snapshot,
                thruster,
                THRUSTER_ROWS,
                THRUSTERS,
                Thruster::owner,
                |row| ComponentCells {
                    concrete: row.source().source_type().value().copied(),
                    singles: [
                        &row.operating.thrust_capacity,
                        &row.operating.thrust_capacity_new,
                    ],
                },
            )
        },
    )??;
    Ok(())
}

fn verify_family<Row: Serialize, const N: usize>(
    evidence: &CatalogComponentEvidence<'_>,
    snapshot: &EquipmentSnapshot<'_, Row>,
    index: u32,
    table: &str,
    case: WitnessCase<N>,
    owner: impl Fn(&Row) -> &ComponentOwner,
    cells: impl for<'row> Fn(&'row Row) -> ComponentCells<'row, N>,
) -> Result {
    let mut positive = false;
    evidence.verify(
        snapshot,
        index,
        &[case.kind],
        table,
        owner,
        |row, full, original, trace| {
            let row = cells(row);
            assert!(
                row.concrete == Some(case.kind),
                "exact original component type"
            );
            for ((field, path), output) in case.fields.iter().zip(row.singles) {
                let origin = full
                    .pointer(path)
                    .ok_or("the Full producer omitted the flight field")?;
                positive |= single(output, origin, original.field(field), trace)?;
            }
            Ok(())
        },
    )?;
    assert!(
        positive,
        "the selected family contributed an original typed Single"
    );
    Ok(())
}

fn single<'source>(
    output: &SourcedValue<ResourceFloat32>,
    full: &Value,
    original: Option<&Original<'source>>,
    trace: &Trace<'_, 'source>,
) -> Result<bool> {
    match original {
        Some(raw @ Original::Single(expected)) => {
            assert!(
                output.state() == SourceValueState::Present,
                "authored Single is present"
            );
            assert!(
                output.value().map(ResourceFloat32::raw_bits) == Some(expected.to_bits()),
                "exact original Single bits"
            );
            trace.check(full, raw, "payload")?;
            Ok(true)
        }
        Some(raw @ Original::Null) => {
            assert!(
                output.state() == SourceValueState::Null,
                "authored null retains its state"
            );
            trace.check(full, raw, "selector")?;
            Ok(false)
        }
        None => {
            assert!(
                output.state() == SourceValueState::Absent,
                "absent original field retains its state"
            );
            Ok(false)
        }
        _ => Err("the selected witness field must be an original Single or null".into()),
    }
}
