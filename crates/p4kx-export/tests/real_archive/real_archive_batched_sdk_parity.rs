// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;

use p4kx_export::catalog_queries::{CatalogLanguageSelection, ProvenanceMode};
use p4kx_export::mining_locations::{MiningLocationOptions, MiningLocationSnapshot};
use p4kx_export::{
    ClientProfileWriteOutcome, ProfileDocument, ProfileKind, ProfileState,
    read_client_profile_settings, write_client_profile_settings_with_origins,
};
use p4kx_extraction::{Archive, ArchiveWatch, DataForgeEntry, Language};
use serde_json::Value;

use crate::real_archive_catalog_table_parity::{self, Counts, Origins, TestResult};
use crate::real_archive_mining_sdk_parity::MiningProof;
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_turret_health_sdk;
use crate::real_archive_verification;

const TURRET: &str = "/configurations/turretHealth";
const PROFILES: &str = "/configurations/clientProfileSettings/documents";
const PRODUCER: &str = "P4KX_BATCHED_CATALOG_PRODUCER_REVISION";

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_mining_turret_and_profiles_match_one_complete_catalog() -> TestResult {
    let revision = env::var(PRODUCER)?;
    real_archive_catalog_table_parity::with_bound_measurement_from_producer(
        &revision,
        |archive, measurement| {
            let watch = ArchiveWatch::new(archive);
            let mut origins = Origins::default();
            watch.check()?;
            let (turret, mining) = {
                let entry = DataForgeEntry::read(archive)?;
                let turret = real_archive_turret_health_sdk::prepare_turret_health(
                    archive,
                    &entry,
                    &mut origins,
                )?;
                (turret, full_mining(archive, &entry)?)
            };
            let (turret_uses, turret_sources) = origins.contributing_counts();
            let documents = exported_profile_documents(archive, &mut origins)?;
            let proof = MiningProof::new(archive, &mining)?;
            watch.check()?;
            let counts = measurement.verify_tables_arrays_and_mining(
                [TURRET],
                &turret.tables,
                &[(PROFILES, &documents)],
                &origins,
                &proof,
            )?;
            watch.check()?;
            turret.report(&Counts {
                rows: counts.rows,
                source_uses: turret_uses,
                physical_sources: turret_sources,
            });
            real_archive_verification::print_line(&format!(
                "complete batched SDK parity: logicalLocations={} turretRows={} profileDocuments={} turretProfileSourceUses={} turretProfilePhysicalSources={}",
                mining.harvestable_locations.len(),
                counts.rows[0],
                documents.len(),
                counts.source_uses,
                counts.physical_sources,
            ));
            Ok(())
        },
    )
}

#[test]
#[ignore = "same Build: configure a complete Full Catalog with mining and client profiles"]
fn installed_mining_and_profiles_match_one_complete_catalog() -> TestResult {
    let revision = env::var(PRODUCER)?;
    real_archive_catalog_table_parity::with_bound_measurement_from_producer(
        &revision,
        |archive, measurement| {
            let watch = ArchiveWatch::new(archive);
            watch.check()?;
            let mining = {
                let entry = DataForgeEntry::read(archive)?;
                full_mining(archive, &entry)?
            };
            let mut origins = Origins::default();
            let documents = exported_profile_documents(archive, &mut origins)?;
            let proof = MiningProof::new(archive, &mining)?;
            watch.check()?;
            let counts = measurement.verify_tables_arrays_and_mining(
                [],
                &[],
                &[(PROFILES, &documents)],
                &origins,
                &proof,
            )?;
            watch.check()?;
            real_archive_verification::print_line(&format!(
                "complete Mining and Client Profile SDK parity: logicalLocations={} profileDocuments={} profileSourceUses={} profilePhysicalSources={}",
                mining.harvestable_locations.len(),
                documents.len(),
                counts.source_uses,
                counts.physical_sources,
            ));
            Ok(())
        },
    )
}

fn full_mining(archive: &Archive, entry: &DataForgeEntry) -> TestResult<MiningLocationSnapshot> {
    let languages = CatalogLanguageSelection::Selected(&[Language::English]);
    let session = equipment_input::full_source_session_from(archive, entry, languages)?;
    Ok(session.read_mining_locations(MiningLocationOptions::new(Language::English, None))?)
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_profile_documents_sdk_cold_all() -> TestResult {
    equipment_input::with_archive(|archive| {
        let report = read_client_profile_settings(archive, None)?;
        let build = archive.build().ok_or("the bound Archive lacks a Build")?;
        if report.build() != Some(build)
            || report.settings().has_failed_inputs()
            || report.provenance().source_count() != 0
            || report.provenance().use_count() != 0
        {
            return Err("client profiles require the bound Build and a marker-only result".into());
        }
        let [general, virtual_reality] = report.settings().documents() else {
            return Err("client profiles require both canonical document roles".into());
        };
        verify_profile(general, ProfileKind::General)?;
        verify_profile(virtual_reality, ProfileKind::VirtualReality)?;
        real_archive_verification::print_line(
            "Client Profile SDK cold: documents=2 sourceUses=0 physicalSources=0",
        );
        Ok(())
    })
}

fn exported_profile_documents(archive: &Archive, origins: &mut Origins) -> TestResult<Vec<Value>> {
    let mut output = Vec::new();
    let outcome = write_client_profile_settings_with_origins(archive, None, &mut output)?;
    if outcome != ClientProfileWriteOutcome::Complete {
        return Err("the standalone client profile export requires complete inputs".into());
    }
    let mut document: Value = serde_json::from_slice(&output)?;
    let rows: Vec<Value> = serde_json::from_value(
        document
            .pointer_mut("/settings/documents")
            .ok_or("missing standalone profile documents")?
            .take(),
    )?;
    if rows.len() != 2
        || rows
            .iter()
            .any(|row| row.pointer("/status/sourceSetComplete") != Some(&Value::Bool(true)))
    {
        return Err(
            "the standalone export requires both profile roles with complete origin evidence"
                .into(),
        );
    }
    origins.extend_export_document(&document, &rows)?;
    Ok(rows)
}

fn verify_profile(document: &ProfileDocument, kind: ProfileKind) -> TestResult {
    let origin = document.status().origin();
    if document.kind() != kind
        || origin.provenance_mode() != ProvenanceMode::MarkersOnly
        || !origin.source_uses_refs().is_empty()
    {
        return Err("profile roles must retain markers without source-use references".into());
    }
    let valid = match document.status().value() {
        Some(ProfileState::Read) => {
            document.candidates().len() == 1 && !document.elements().is_empty()
        }
        Some(ProfileState::Missing) => {
            document.candidates().is_empty() && document.elements().is_empty()
        }
        _ => false,
    };
    if !valid {
        return Err("profiles require a readable source or proven directory absence".into());
    }
    Ok(())
}
