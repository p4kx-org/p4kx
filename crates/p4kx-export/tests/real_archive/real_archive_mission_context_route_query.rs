// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_export::catalog_queries::contract_scenarios::ContractScenario;
use p4kx_export::catalog_queries::contract_template_context::{
    ContractTemplateContextSnapshot, TemplateDefinition, TemplateProjection,
};
use p4kx_export::catalog_queries::mission_broker_context::{
    BrokerDefinition, BrokerProjection, MissionBrokerContextSnapshot,
};
use p4kx_export::catalog_queries::{
    CanonicalText, CatalogRecordCoverage, CatalogRecordSelection, ContractGeneratorDefinition,
    ContractSnapshot, DatasetAvailability, GameTextRef, ParsedCatalogQueries,
};
use p4kx_extraction::{Archive, Build, Language, SourceInventory};
use serde::Serialize;
use serde_json::{Value, json};

use super::{Route, RowProof, TestResult};
use crate::real_archive_marker_sdk_ab::{ProbeMode, Rows, Workload};

#[path = "real_archive_contract_projection_parity.rs"]
mod contract_projections;
#[path = "real_archive_mission_context_owner_scope.rs"]
mod owner_scope;

use contract_projections::markers;
use owner_scope::OwnerScope;
pub(super) use owner_scope::OwnerScopes;

#[path = "real_archive_mission_context_texts.rs"]
mod mission_texts;

#[derive(Default)]
struct TextRows<'snapshot, 'source> {
    protected: Vec<&'snapshot CanonicalText<'source, GameTextRef>>,
    languages: &'snapshot [Language],
}

impl<'snapshot, 'source> TextRows<'snapshot, 'source> {
    fn select(
        registry: &'snapshot [CanonicalText<'source, GameTextRef>],
        mut wanted: HashSet<&str>,
    ) -> TestResult<Vec<&'snapshot CanonicalText<'source, GameTextRef>>> {
        let mut protected = Vec::new();
        for row in registry {
            if row
                .id()
                .value()
                .is_some_and(|id| wanted.remove(id.as_str()))
            {
                protected.push(row);
            }
        }
        if !wanted.is_empty() {
            return Err("a selected mission row lacks its protected text definition".into());
        }
        Ok(protected)
    }

    fn localized(
        registry: &'snapshot [CanonicalText<'source, GameTextRef>],
        languages: &'snapshot [Language],
        wanted: HashSet<&str>,
    ) -> TestResult<Self> {
        let protected = Self::select(registry, wanted)?;
        Ok(Self {
            protected,
            languages,
        })
    }
}

struct Snapshot<'data, 'source, Row> {
    build: Option<&'data Build>,
    availability: DatasetAvailability,
    coverage: &'data CatalogRecordCoverage,
    rows: &'data [Row],
    texts: TextRows<'data, 'source>,
    inventory: &'data SourceInventory,
    contract_markers: Option<markers::Markers>,
}

fn with_contract_markers(
    mut claim: Value,
    contract_markers: Option<markers::Markers>,
) -> TestResult<Value> {
    if let Some(sequences) = contract_markers {
        claim
            .as_object_mut()
            .ok_or("mission route claim object")?
            .insert(
                "contractMarkers".to_owned(),
                serde_json::to_value(sequences)?,
            );
    }
    Ok(claim)
}

struct Probe<'archive, 'proof> {
    archive: &'archive Archive,
    route: Route,
    scope: Option<&'proof OwnerScope>,
    retained: Option<&'proof mut RowProof>,
}

impl Probe<'_, '_> {
    fn finish(&mut self, snapshot: Snapshot<'_, '_, impl Serialize>) -> TestResult<Value> {
        let Snapshot {
            build,
            availability,
            coverage,
            rows,
            texts,
            inventory,
            contract_markers,
        } = snapshot;
        let complete = coverage.unreadable_headers.is_empty()
            && coverage.unreadable_bodies.is_empty()
            && coverage.incomplete_fields.is_empty()
            && self
                .scope
                .is_none_or(|scope| coverage.skipped_leftovers == scope.skipped);
        if build.is_none()
            || build != self.archive.build()
            || !matches!(availability, DatasetAvailability::Available)
            || rows.is_empty()
            || !complete
        {
            return Err(format!(
                "{}: incomplete physical route, availability={availability:?} rows={} coverage={coverage:?}",
                self.route.dataset(),
                rows.len(),
            )
            .into());
        }
        let mut markers = Rows::new(ProbeMode::MarkersOnly, Workload::Verification)?;
        markers.observe_inventory(inventory)?;
        for row in rows {
            markers.observe_row(row)?;
        }
        for row in &texts.protected {
            markers.observe_row(row)?;
        }
        if let Some(retained) = &mut self.retained {
            retained.retain(self.route, availability, rows, &texts.protected)?;
        }
        let build = build.ok_or("the bound mission query has no Build")?;
        let scope = json!({
            "build": [build.change_number(), build.version(), build.branch(), build.build_id()],
            "dataset": self.route.dataset(),
            "availability": availability,
            "rows": rows.len(),
            "skippedLeftovers": coverage.skipped_leftovers,
            "languages": texts.languages.iter().copied().map(Language::code).collect::<Vec<_>>(),
        });
        let evidence = markers.finish(&scope)?;
        let [values, markers, scope_coverage] = evidence.value_marker_digests();
        let claim = json!({
            "scope": scope,
            "valuesSha256": values,
            "triStateSha256": markers,
            "scopeCoverageSha256": scope_coverage,
        });
        with_contract_markers(claim, contract_markers)
    }

    fn check_templates(
        scope: Option<&OwnerScope>,
        snapshot: &ContractTemplateContextSnapshot<'_>,
    ) -> TestResult {
        if !snapshot.contextual_failures.is_empty() || !snapshot.tag_failures.is_empty() {
            return Err("the Template context has original projection or Tag failures".into());
        }
        if snapshot.rows.len() != snapshot.owners.len() {
            return Err("the Template context does not cover its complete owner scope".into());
        }
        if let Some(scope) = scope {
            scope.check_headers(snapshot.owners.iter().map(TemplateDefinition::header))?;
            scope.check_positions(
                snapshot
                    .rows
                    .iter()
                    .map(|row| row.template().record_index()),
            )?;
            if snapshot
                .rows
                .iter()
                .any(|row| snapshot.owner(row.template()).is_none())
            {
                return Err("the Template context names a foreign original arena".into());
            }
        }
        Ok(())
    }

    fn templates(&mut self, snapshot: &ContractTemplateContextSnapshot<'_>) -> TestResult<Value> {
        Self::check_templates(self.scope, snapshot)?;
        self.finish(Snapshot {
            build: snapshot.build.as_ref(),
            availability: snapshot.availability,
            coverage: &snapshot.coverage,
            rows: &snapshot.rows,
            texts: TextRows::localized(
                &snapshot.game_texts,
                &snapshot.available_languages,
                mission_texts::localizations(
                    snapshot
                        .rows
                        .iter()
                        .flat_map(TemplateProjection::localizations),
                ),
            )?,
            inventory: &snapshot.source_inventory,
            contract_markers: Some(markers::templates(snapshot)?),
        })
    }

    fn check_brokers(
        scope: Option<&OwnerScope>,
        snapshot: &MissionBrokerContextSnapshot<'_>,
    ) -> TestResult {
        if !snapshot.contextual_failures.is_empty()
            || !snapshot.tag_failures.is_empty()
            || !snapshot.reward_failures.is_empty()
            || !snapshot.incomplete_reward_fields.is_empty()
        {
            return Err(
                "the Broker context has incomplete original projection, reward or Tag coverage"
                    .into(),
            );
        }
        if snapshot.rows.len() != snapshot.owners.len() {
            return Err("the Broker context does not cover its complete owner scope".into());
        }
        if let Some(scope) = scope {
            scope.check_headers(snapshot.owners.iter().map(BrokerDefinition::header))?;
            scope.check_positions(
                snapshot
                    .rows
                    .iter()
                    .map(|row| row.broker().physical().record_index()),
            )?;
            if snapshot
                .rows
                .iter()
                .any(|row| snapshot.owner(row.broker()).is_none())
            {
                return Err("the Broker context names a foreign original arena".into());
            }
        }
        Ok(())
    }

    fn brokers(&mut self, snapshot: &MissionBrokerContextSnapshot<'_>) -> TestResult<Value> {
        Self::check_brokers(self.scope, snapshot)?;
        self.finish(Snapshot {
            build: snapshot.build.as_ref(),
            availability: snapshot.availability,
            coverage: &snapshot.coverage,
            rows: &snapshot.rows,
            texts: TextRows::localized(
                &snapshot.game_texts,
                &snapshot.available_languages,
                mission_texts::localizations(
                    snapshot
                        .rows
                        .iter()
                        .flat_map(BrokerProjection::localizations),
                ),
            )?,
            inventory: &snapshot.source_inventory,
            contract_markers: Some(markers::brokers(snapshot)?),
        })
    }

    fn property_sets(&mut self, snapshot: &ContractSnapshot<'_>) -> TestResult<Value> {
        let dependencies = &snapshot.coverage.dependencies;
        if !snapshot.coverage.projection_failures.is_empty()
            || !dependencies.forward_failures.is_empty()
            || !dependencies.survey_failures.is_empty()
            || !dependencies.unreadable_headers.is_empty()
        {
            return Err(
                "authored mission property sets have incomplete Generator dependency coverage"
                    .into(),
            );
        }
        if let Some(scope) = self.scope {
            scope.check_positions(dependencies.surveyed_generators.iter().copied())?;
        }
        let owners = self.scope.map(OwnerScope::guids);
        let mut found = HashSet::new();
        for row in &snapshot.mission_property_sets {
            if row.source_type != "ContractGenerator"
                || row.record_path.is_empty()
                || row.source_location.is_empty()
                || owners
                    .as_ref()
                    .is_some_and(|owners| !owners.contains(&row.record_guid.get()))
                || !found.insert(row.guid.get())
            {
                return Err("a mission property set has invalid physical authored identity".into());
            }
        }
        self.finish(Snapshot {
            build: snapshot.build.as_ref(),
            availability: snapshot.availability,
            coverage: &snapshot.coverage.selected,
            rows: &snapshot.mission_property_sets,
            texts: TextRows::localized(
                &snapshot.game_texts,
                &snapshot.available_languages,
                mission_texts::property_sets(&snapshot.mission_property_sets)?,
            )?,
            inventory: &snapshot.source_inventory,
            contract_markers: Some(markers::contracts(snapshot)?),
        })
    }
}

pub(super) fn observe<'proof>(
    archive: &Archive,
    parsed: &ParsedCatalogQueries<'_>,
    route: Route,
    scope: Option<&'proof OwnerScope>,
    retained: Option<&'proof mut RowProof>,
) -> TestResult<Value> {
    let mut probe = Probe {
        archive,
        route,
        scope,
        retained,
    };
    let all = CatalogRecordSelection::All;
    match route {
        Route::Generators => parsed.with_contract_generators(all, None, |snapshot| {
            if !snapshot.projection_failures.is_empty() {
                return Err(
                    "the raw Generator projection has failed source interpretations".into(),
                );
            }
            if let Some(scope) = scope {
                scope.check_headers(
                    snapshot
                        .rows
                        .iter()
                        .map(ContractGeneratorDefinition::header),
                )?;
            }
            probe.finish(Snapshot {
                build: snapshot.build.as_ref(),
                availability: snapshot.availability,
                coverage: &snapshot.coverage,
                rows: &snapshot.rows,
                texts: TextRows::default(),
                inventory: &snapshot.source_inventory,
                contract_markers: None,
            })
        })?,
        Route::Scenarios => parsed.with_contract_scenarios(all, None, |snapshot| {
            if let Some(scope) = scope {
                scope.check_headers(snapshot.rows.iter().map(ContractScenario::source))?;
            }
            probe.finish(Snapshot {
                build: snapshot.build.as_ref(),
                availability: snapshot.availability,
                coverage: &snapshot.coverage,
                rows: &snapshot.rows,
                texts: TextRows::default(),
                inventory: &snapshot.source_inventory,
                contract_markers: None,
            })
        })?,
        Route::Templates => parsed
            .with_contract_template_context(all, None, |snapshot| probe.templates(&snapshot))?,
        Route::Brokers => {
            parsed.with_mission_broker_context(all, None, |snapshot| probe.brokers(&snapshot))?
        }
        Route::PropertySets => {
            parsed.with_contracts(all, None, |snapshot| probe.property_sets(&snapshot))?
        }
    }
}
