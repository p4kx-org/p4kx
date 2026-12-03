// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::env;

use p4kx_export::catalog_queries::mission_definitions::{
    MissionDefinitionFamily, MissionDefinitionRows, MissionDefinitionSelection,
    MissionItemDefinition, MissionModuleDeclaration, MissionScenarioDefinition,
};
use p4kx_export::catalog_queries::{
    CanonicalRecordHeader, CanonicalText, CatalogLanguageSelection, CatalogQuerySession,
    CatalogRecordCoverage, CatalogRecordSelection, DatasetAvailability, GameTextRef,
    MissionLocalityDefinition, MissionType, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, Build, SourceInventory};
use serde::Serialize;
use serde_json::Value;

use crate::real_archive_catalog_table_parity::{
    DefinitionOwner, StreamedDefinitionDigests, TestResult, require_marker_inventory,
    with_bound_measurement_from_producer,
};
use crate::real_archive_scoped_equipment_sdk::{component_family_parity, equipment_input};
use crate::real_archive_verification::print_line;

#[path = "real_archive_mission_owner_definition_sdk.rs"]
mod owner_definitions;
#[path = "real_archive_mission_definition_texts.rs"]
mod texts;

use texts::{require_item_text_closure, require_no_locales, require_protected_text_closure};

#[derive(Clone, Copy)]
enum Family {
    Scenarios,
    Modules,
    Items,
    Localities,
    Types,
}

const FAMILIES: [Family; 5] = [
    Family::Scenarios,
    Family::Modules,
    Family::Items,
    Family::Localities,
    Family::Types,
];

#[derive(Clone, Copy)]
struct DefinitionEvidence<'rows, 'source> {
    build: Option<&'rows Build>,
    availability: DatasetAvailability,
    coverage: &'rows CatalogRecordCoverage,
    inventory: &'rows SourceInventory,
    protected: &'rows [CanonicalText<'source, GameTextRef>],
}

struct Retention<'proof, 'scratch> {
    table: usize,
    proof: &'proof mut StreamedDefinitionDigests<'scratch, { FAMILIES.len() }>,
}

impl Family {
    const fn path(self) -> &'static str {
        match self {
            Self::Scenarios => "/definitions/missionScenarios",
            Self::Modules => "/definitions/missionModuleDeclarations",
            Self::Items => "/definitions/missionItems",
            Self::Localities => "/definitions/missionLocalities",
            Self::Types => "/definitions/missionTypes",
        }
    }

    fn query(
        self,
        archive: &Archive,
        parsed: &ParsedCatalogQueries<'_>,
        retention: Option<Retention<'_, '_>>,
    ) -> TestResult {
        let family = match self {
            Self::Scenarios => MissionDefinitionFamily::Scenarios,
            Self::Modules => MissionDefinitionFamily::Modules,
            Self::Items => MissionDefinitionFamily::Items,
            Self::Localities => return self.query_localities(archive, parsed, retention),
            Self::Types => return self.query_types(archive, parsed, retention),
        };
        self.query_standard(archive, parsed, family, retention)
    }

    fn query_standard(
        self,
        archive: &Archive,
        parsed: &ParsedCatalogQueries<'_>,
        family: MissionDefinitionFamily,
        retention: Option<Retention<'_, '_>>,
    ) -> TestResult {
        let selection = MissionDefinitionSelection::new(family, CatalogRecordSelection::All);
        parsed.with_mission_definitions(selection, None, |snapshot| {
            let evidence = DefinitionEvidence {
                build: snapshot.build.as_ref(),
                availability: snapshot.availability,
                coverage: &snapshot.coverage,
                inventory: &snapshot.source_inventory,
                protected: &snapshot.game_texts,
            };
            match (self, &snapshot.rows) {
                (Self::Scenarios, MissionDefinitionRows::Scenarios(rows)) => {
                    require_no_locales(&snapshot)?;
                    self.observe(
                        archive,
                        evidence,
                        rows,
                        MissionScenarioDefinition::header,
                        retention,
                    )
                }
                (Self::Modules, MissionDefinitionRows::Modules(rows)) => {
                    require_no_locales(&snapshot)?;
                    self.observe(
                        archive,
                        evidence,
                        rows,
                        MissionModuleDeclaration::header,
                        retention,
                    )
                }
                (Self::Items, MissionDefinitionRows::Items(rows)) => {
                    require_item_text_closure(&snapshot, rows)?;
                    self.observe(
                        archive,
                        evidence,
                        rows,
                        MissionItemDefinition::header,
                        retention,
                    )
                }
                _ => Err("mission definition query returned a different selected family".into()),
            }
        })?
    }

    fn query_localities(
        self,
        archive: &Archive,
        parsed: &ParsedCatalogQueries<'_>,
        retention: Option<Retention<'_, '_>>,
    ) -> TestResult {
        parsed.with_mission_localities(CatalogRecordSelection::All, None, |snapshot| {
            let evidence = DefinitionEvidence {
                build: snapshot.build.as_ref(),
                availability: snapshot.availability,
                coverage: &snapshot.coverage,
                inventory: &snapshot.source_inventory,
                protected: &[],
            };
            self.observe(
                archive,
                evidence,
                &snapshot.rows,
                MissionLocalityDefinition::header,
                retention,
            )
        })?
    }

    fn query_types(
        self,
        archive: &Archive,
        parsed: &ParsedCatalogQueries<'_>,
        retention: Option<Retention<'_, '_>>,
    ) -> TestResult {
        parsed.with_mission_types(CatalogRecordSelection::All, None, |snapshot| {
            let references = snapshot
                .rows
                .iter()
                .filter_map(|row| row.type_name().value())
                .map(GameTextRef::as_str);
            require_protected_text_closure(
                self.path(),
                &snapshot.requested_languages,
                &snapshot.available_languages,
                references,
                &snapshot.game_texts,
            )?;
            let evidence = DefinitionEvidence {
                build: snapshot.build.as_ref(),
                availability: snapshot.availability,
                coverage: &snapshot.coverage,
                inventory: &snapshot.source_inventory,
                protected: &snapshot.game_texts,
            };
            self.observe(
                archive,
                evidence,
                &snapshot.rows,
                MissionType::header,
                retention,
            )
        })?
    }

    fn observe<'source, Row: Serialize>(
        self,
        archive: &Archive,
        evidence: DefinitionEvidence<'_, 'source>,
        rows: &[Row],
        header: impl for<'row> Fn(&'row Row) -> &'row CanonicalRecordHeader<'source>,
        retention: Option<Retention<'_, '_>>,
    ) -> TestResult {
        let path = self.path();
        let DefinitionEvidence {
            build,
            availability,
            coverage,
            inventory,
            protected,
        } = evidence;
        if build.is_none() || build != archive.build() {
            return Err(format!("{path}: mission definition query has a different Build").into());
        }
        component_family_parity::require_complete(path, availability, rows.len(), coverage)?;
        if coverage.skipped_leftovers != 0 {
            return Err(format!("{path}: unexpected mission definition policy exclusions").into());
        }
        require_record_order(rows, header)?;

        let uses = inventory.use_count();
        let sources = inventory.source_count();
        require_marker_inventory(inventory)?;
        if let Some(retention) = retention {
            retention
                .proof
                .retain(retention.table, availability, rows, inventory)?;
            retention
                .proof
                .retain_marker_texts(&[] as &[Value], protected)?;
        }
        let state = match (availability, rows.is_empty()) {
            (DatasetAvailability::Available, false) => "present",
            (DatasetAvailability::Available, true) => "complete-empty",
            (DatasetAvailability::Absent, true) => "absent-type",
            _ => return Err("unresolved mission definition availability".into()),
        };
        print_line(&format!(
            "Mission definitions SDK: dataset={path} availability={availability:?} rowEvidence={state} rows={} inventoryUses={uses} inventorySources={sources} skippedLeftovers={}",
            rows.len(),
            coverage.skipped_leftovers,
        ));
        Ok(())
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct DefinitionPosition {
    guid: String,
    record_index: u32,
}

#[derive(Default)]
struct DefinitionOrder {
    previous: Option<DefinitionPosition>,
    indices: HashSet<u32>,
}

impl DefinitionOrder {
    fn observe(&mut self, header: &CanonicalRecordHeader<'_>) -> TestResult {
        let current = DefinitionPosition {
            guid: header
                .guid()
                .value()
                .ok_or("missing mission definition GUID")?
                .to_string(),
            record_index: *header
                .record_index()
                .value()
                .ok_or("missing mission definition Record index")?,
        };
        if !self.indices.insert(current.record_index)
            || self
                .previous
                .as_ref()
                .is_some_and(|previous| previous >= &current)
        {
            return Err("mission definitions repeat a physical Record or differ from canonical GUID and Record order".into());
        }
        self.previous = Some(current);
        Ok(())
    }
}

fn require_record_order<'source, Row>(
    rows: &[Row],
    header: impl for<'row> Fn(&'row Row) -> &'row CanonicalRecordHeader<'source>,
) -> TestResult {
    let mut order = DefinitionOrder::default();
    for row in rows {
        order.observe(header(row))?;
    }
    Ok(())
}

#[test]
#[ignore = "same Build: configure the installed Archive and exact completed Normal producer"]
fn installed_mission_definitions_match_one_complete_catalog() -> TestResult {
    let revision = env::var("P4KX_MISSION_DEFINITION_CATALOG_PRODUCER_REVISION")?;
    with_bound_measurement_from_producer(&revision, |archive, measurement| {
        let scratch = tempfile::tempdir()?;
        let mut proof = StreamedDefinitionDigests::new(
            scratch.path(),
            [DefinitionOwner::Record; FAMILIES.len()],
        );
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::AllAvailable, None)?;
        let parsed = session.parsed(None)?;
        for (table, family) in FAMILIES.into_iter().enumerate() {
            family.query(
                archive,
                &parsed,
                Some(Retention {
                    table,
                    proof: &mut proof,
                }),
            )?;
        }
        let counts =
            proof.compare_tables_with_retained_origins(measurement, FAMILIES.map(Family::path))?;
        print_line(&format!(
            "complete mission definition SDK parity: rows={:?} sourceUses={} physicalSources={}",
            counts.rows, counts.source_uses, counts.physical_sources,
        ));
        Ok(())
    })
}

#[test]
#[ignore = "standalone cold query: configure the installed Archive and one exact dataset path"]
fn installed_mission_definition_cold_query() -> TestResult {
    let path = env::var("P4KX_MISSION_DEFINITION_SDK_COLD_DATASET")?;
    let family = FAMILIES
        .into_iter()
        .find(|family| family.path() == path)
        .ok_or("configure one exact mission definition dataset path")?;
    equipment_input::with_archive(|archive| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::AllAvailable, None)?;
        let parsed = session.parsed(None)?;
        family.query(archive, &parsed, None)
    })
}

#[test]
fn mission_definition_parity_requires_the_present_physical_record() -> TestResult {
    use serde_json::json;

    let row = json!({"recordIndex": {"state": "present", "value": 19}});
    let foreign = json!({"owner": {"ownerRecordIndex": {"state": "present", "value": 19}}});
    let unavailable = json!({"recordIndex": {"state": "unavailable", "value": 19}});
    assert_eq!(
        DefinitionOwner::Record.physical_index(&row)?,
        19,
        "the original definition Record"
    );
    assert!(
        DefinitionOwner::Record.physical_index(&foreign).is_err(),
        "a component owner is a different physical identity"
    );
    assert!(
        DefinitionOwner::Record
            .physical_index(&unavailable)
            .is_err(),
        "the physical Record index must be present"
    );
    Ok(())
}
