// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;
use std::time::UNIX_EPOCH;

use p4kx_export::catalog_queries::DatasetAvailability;
use p4kx_export::catalog_queries::law::{LawRows, LawSnapshot};
use p4kx_export::{
    CatalogOptions, CatalogPublicationMode, CatalogSummary, Kind, build_catalog_from,
};
use p4kx_extraction::{Archive, DataForgeEntry, Filter, ProvenanceMode};
use serde::Serialize;
use serde_json::Value;

use super::original::{FAMILIES, Family};
use crate::catalog_v3_consumer;
use crate::real_archive_catalog_table_parity::{
    Origins, Table, TestResult, capture_rows, first_difference, project_full_value, wire_row,
};
use crate::real_archive_shop_inventory_v3::verify_build;

struct ScopedCatalog {
    document: Value,
    summary: CatalogSummary,
}

#[derive(Clone, Copy)]
pub(super) struct ProducerTable<'catalog> {
    pub(super) availability: DatasetAvailability,
    pub(super) rows: &'catalog [Value],
}

pub(super) struct LawProducer {
    law: ScopedCatalog,
    security: Option<ScopedCatalog>,
}

impl LawProducer {
    pub(super) fn read(
        archive: &Archive,
        entry: &DataForgeEntry,
        filters: (Filter, Option<Filter>),
    ) -> TestResult<Self> {
        let (law, security) = filters;
        Ok(Self {
            law: ScopedCatalog::read(archive, entry, &law)?,
            security: security
                .as_ref()
                .map(|filter| ScopedCatalog::read(archive, entry, filter))
                .transpose()?,
        })
    }

    fn scope(&self, family: Family) -> &ScopedCatalog {
        if family.kind == Kind::SecurityNetworkManifests {
            self.security.as_ref().unwrap_or(&self.law)
        } else {
            &self.law
        }
    }

    pub(super) fn document(&self, family: Family) -> &Value {
        &self.scope(family).document
    }

    pub(super) fn table(&self, family: Family) -> TestResult<ProducerTable<'_>> {
        let document = self.document(family);
        let location = document
            .pointer(family.path)
            .ok_or("scoped Full law table")?;
        let availability = match location.get("availability").and_then(Value::as_str) {
            Some("available") => DatasetAvailability::Available,
            Some("absent") => DatasetAvailability::Absent,
            _ => {
                return Err(format!("invalid original law availability at {}", family.path).into());
            }
        };
        let rows = catalog_v3_consumer::rows(document, family.kind)?;
        Ok(ProducerTable { availability, rows })
    }

    pub(super) fn compare_markers(&self, sdk: &LawSnapshot<'_>) -> TestResult {
        let [infractions, sets, jurisdictions, security] = FAMILIES;
        self.compare_table(infractions, sdk.infractions.as_ref())?;
        self.compare_table(sets, sdk.infraction_sets.as_ref())?;
        self.compare_table(jurisdictions, sdk.jurisdictions.as_ref())?;
        self.compare_table(security, sdk.security_network_manifests.as_ref())?;
        let texts = self.selected_texts()?;
        compare_marker_rows("/texts/publicNames", texts.public, &sdk.public_names)?;
        compare_marker_rows("/texts/gameTexts", texts.protected, &sdk.game_texts)
    }

    fn compare_table<Row: Serialize>(
        &self,
        family: Family,
        sdk: Option<&LawRows<Row>>,
    ) -> TestResult {
        let sdk = sdk.ok_or("requested law SDK family")?;
        let expected = self.table(family)?;
        if std::mem::discriminant(&sdk.availability)
            != std::mem::discriminant(&expected.availability)
        {
            return Err(format!("law SDK availability differs at {}", family.path).into());
        }
        compare_marker_rows(family.path, expected.rows, &sdk.rows)
    }

    pub(super) fn capture_tables(&self, origins: &mut Origins) -> TestResult<[Table; 4]> {
        let [infractions, sets, jurisdictions, security] = FAMILIES;
        Ok([
            self.capture(infractions, origins)?,
            self.capture(sets, origins)?,
            self.capture(jurisdictions, origins)?,
            self.capture(security, origins)?,
        ])
    }

    fn capture(&self, family: Family, origins: &mut Origins) -> TestResult<Table> {
        let table = self.table(family)?;
        let inventory = self.scope(family).summary.source_inventory();
        capture_rows(table.availability, table.rows, inventory, origins, |row| {
            row.pointer("/recordIndex/value")
                .and_then(Value::as_u64)
                .ok_or_else(|| "original physical law Record identity".into())
        })
    }

    fn selected_texts(&self) -> TestResult<SelectedTexts<'_>> {
        let [infractions, sets, jurisdictions, _] = FAMILIES;
        let mut public = BTreeSet::new();
        let mut protected = BTreeSet::new();
        for row in self.table(infractions)?.rows {
            public.extend(text_id(row, "/name/value"));
            protected.extend(text_id(row, "/description/value"));
            if let Some(parameters) = row.pointer("/defaultParameters/value") {
                warnings(parameters, &mut protected);
            }
        }
        for row in self.table(sets)?.rows {
            override_warnings(row, &mut protected);
        }
        for row in self.table(jurisdictions)?.rows {
            public.extend(text_id(row, "/name/value"));
            override_warnings(row, &mut protected);
            if let Some(slots) = row
                .pointer("/impoundingDefinitions/value")
                .and_then(Value::as_array)
            {
                for slot in slots {
                    public.extend(text_id(slot, "/value/name/value"));
                }
            }
        }
        Ok(SelectedTexts {
            public: select_texts(&self.law.document, "/texts/publicNames", public)?,
            protected: select_texts(&self.law.document, "/texts/gameTexts", protected)?,
        })
    }
}

impl ScopedCatalog {
    fn read(archive: &Archive, entry: &DataForgeEntry, filter: &Filter) -> TestResult<Self> {
        let options = CatalogOptions {
            filter: Some(filter),
            publication_mode: CatalogPublicationMode::DiagnosticPartial,
            ..CatalogOptions::new(UNIX_EPOCH)
        };
        let built = build_catalog_from(archive, entry, options.with_full_provenance())?;
        let (bytes, summary) = built.into_parts();
        let document = serde_json::from_slice(&bytes)?;
        if archive.build().is_some() {
            verify_build(archive, &document)?;
        }
        if summary.source_inventory().provenance_mode() != ProvenanceMode::Full {
            return Err("scoped law producer did not retain the Full evidence profile".into());
        }
        Ok(Self { document, summary })
    }
}

struct SelectedTexts<'catalog> {
    public: Vec<&'catalog Value>,
    protected: Vec<&'catalog Value>,
}

fn override_warnings<'row>(owner: &'row Value, protected: &mut BTreeSet<&'row str>) {
    if let Some(uses) = owner
        .pointer("/infractions/value")
        .and_then(Value::as_array)
    {
        for slot in uses {
            if let Some(parameters) = slot.pointer("/value/parameterOverrides/value") {
                warnings(parameters, protected);
            }
        }
    }
}

fn warnings<'row>(parameters: &'row Value, protected: &mut BTreeSet<&'row str>) {
    if let Some(warnings) = parameters
        .pointer("/graceWarnings/value")
        .and_then(Value::as_array)
    {
        protected.extend(warnings.iter().filter_map(|row| text_id(row, "/value")));
    }
}
fn text_id<'row>(row: &'row Value, path: &str) -> Option<&'row str> {
    row.pointer(path).and_then(Value::as_str)
}

fn select_texts<'catalog>(
    catalog: &'catalog Value,
    path: &str,
    mut ids: BTreeSet<&str>,
) -> TestResult<Vec<&'catalog Value>> {
    let rows = catalog
        .pointer(path)
        .and_then(Value::as_array)
        .ok_or("scoped Full law text domain")?;
    let selected = rows
        .iter()
        .filter(|row| text_id(row, "/id/value").is_some_and(|id| ids.remove(id)))
        .collect();
    if !ids.is_empty() {
        return Err(format!("the Full law producer omitted selected text at {path}").into());
    }
    Ok(selected)
}

fn compare_marker_rows<'scope, Row: Serialize>(
    path: &str,
    expected: impl IntoIterator<Item = &'scope Value>,
    actual: &[Row],
) -> TestResult {
    let mut actual = actual.iter();
    for (index, expected) in expected.into_iter().enumerate() {
        let mut expected = expected.clone();
        project_full_value(&mut expected)?;
        let row = actual
            .next()
            .ok_or_else(|| format!("law SDK omitted {path}/{index}"))?;
        if let Some(field) = first_difference(&expected, &wire_row(row)?) {
            return Err(format!("law SDK marker row differs at {path}/{index}{field}").into());
        }
    }
    if actual.next().is_some() {
        return Err(format!("law SDK returned additional rows at {path}").into());
    }
    Ok(())
}

#[test]
fn law_protected_scope_keeps_default_and_override_warning_slots() -> TestResult {
    use serde_json::json;

    let row = json!({
        "defaultParameters": {
            "value": {"graceWarnings": {"value": [{"state": "present", "value": "default"}]}}
        },
        "infractions": {"value": [
            {"value": {"parameterOverrides": {"value": {"graceWarnings": {"value": [
                {"state": "null", "value": null},
                {"state": "present", "value": "override"},
                {"state": "present", "value": "override"}
            ]}}}}}
        ]}
    });
    let mut ids = BTreeSet::new();
    warnings(
        row.pointer("/defaultParameters/value")
            .ok_or("fixture defaults")?,
        &mut ids,
    );
    override_warnings(&row, &mut ids);
    assert_eq!(
        ids,
        BTreeSet::from(["default", "override"]),
        "the protected scope includes declared warnings without duplicate or null IDs"
    );
    Ok(())
}
