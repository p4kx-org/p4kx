// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::loot::{LootDefinitionSnapshot, SubHarvestableMultiConfig};
use p4kx_export::{CatalogOptions, CatalogSummary, build_catalog_from, catalog_schema};
use p4kx_extraction::{
    Archive, DataForgeEntry, FieldPath, SourceLocation, SourceUseDescription, SourceUseRole,
};
use p4kx_testkit::{DataForgeBuilder, TestInstance, TestRecord, TestStruct, TestType, TestValue};
use serde_json::Value;

use super::{DATASET, DEPENDENCY, EARLIER, LATER, TestResult};
use crate::marker_projection::project_full_value;

const ENTITY: &str = "EntityClassDefinition";
const MINEABLE: &str = "MineableParams";
const TARGET: &str = "FixtureMiningTarget";
const SLOT: &str = "/taggedConfigs/0/subHarvestables/0";
const FALLBACK_INDEX: u64 = 5;
const DIRECT_INDEX: u64 = 6;
const COMPOSITION: u128 = 70;
const GLOBAL: u128 = 71;
pub(super) const FALLBACK_ENTITY: u128 = 60;
pub(super) const DIRECT_ENTITY: u128 = 61;

pub(super) fn add_dependencies(data: DataForgeBuilder) -> DataForgeBuilder {
    let fallback = TestRecord::new(
        FALLBACK_ENTITY,
        ENTITY,
        "EntityClassDefinition.Fallback",
        "synthetic/fallback.xml",
    )
    .value(
        "Components",
        TestValue::Array(vec![
            TestValue::Null,
            TestValue::Struct(
                TestInstance::new(MINEABLE)
                    .value("composition", TestValue::Reference(COMPOSITION))
                    .value("globalParams", TestValue::Reference(GLOBAL)),
            ),
            TestValue::Struct(
                TestInstance::new(MINEABLE).value("composition", TestValue::Reference(GLOBAL)),
            ),
        ]),
    );
    data.structure(
        TestStruct::new(ENTITY).array("Components", TestType::StrongPointer(MINEABLE.to_owned())),
    )
    .structure(
        TestStruct::new(MINEABLE)
            .field("composition", TestType::Reference)
            .field("globalParams", TestType::Reference),
    )
    .structure(TestStruct::new(TARGET).field("fixture", TestType::Bool))
    .record(fallback)
    .record(TestRecord::new(
        DIRECT_ENTITY,
        ENTITY,
        "EntityClassDefinition.Direct",
        "synthetic/direct.xml",
    ))
    .record(TestRecord::new(
        COMPOSITION,
        TARGET,
        "FixtureMiningTarget.Composition",
        "synthetic/composition.xml",
    ))
    .record(TestRecord::new(
        GLOBAL,
        TARGET,
        "FixtureMiningTarget.Global",
        "synthetic/global.xml",
    ))
}

pub(super) fn assert_dependency_origins(
    fallback: &SubHarvestableMultiConfig<'_>,
    direct: &SubHarvestableMultiConfig<'_>,
    catalog: &Producer,
) -> TestResult {
    assert_link_values(fallback, direct)?;
    assert_entity_sources(catalog)?;
    assert_mining_sources(catalog)
}

fn assert_link_values(
    fallback: &SubHarvestableMultiConfig<'_>,
    direct: &SubHarvestableMultiConfig<'_>,
) -> TestResult {
    let link = |row: &SubHarvestableMultiConfig<'_>| {
        let tagged = row.tagged_configs.first().ok_or("tagged config")?;
        let slot = tagged.sub_harvestables.first().ok_or("slot")?;
        let link = slot.harvestable.as_ref().ok_or("harvestable")?;
        Ok::<_, &str>((
            link.entity_guid,
            link.mineable_composition_guid,
            link.mining_global_params_guid,
        ))
    };
    let (fallback_entity, composition, global_params) = link(fallback)?;
    let (direct_entity, direct_composition, direct_global_params) = link(direct)?;
    assert!(
        fallback_entity.is_some() && direct_entity.is_some(),
        "both paths select an Entity"
    );
    assert_ne!(
        fallback_entity, direct_entity,
        "the direct override wins over the same preset"
    );
    assert!(
        composition.is_some() && global_params.is_some(),
        "the first MineableParams supplies both fields"
    );
    assert_ne!(
        composition, global_params,
        "the selected dependency references are distinct"
    );
    assert_eq!(
        (direct_composition, direct_global_params),
        (None, None),
        "the direct Entity provides neither mining reference"
    );

    Ok(())
}

fn assert_entity_sources(catalog: &Producer) -> TestResult {
    let fallback_use = cell_uses(catalog, 0, "entityGuid", true)?;
    let direct_use = cell_uses(catalog, 1, "entityGuid", true)?;
    assert!(
        has(
            &fallback_use,
            [u64::from(DEPENDENCY), 1],
            SourceUseRole::Payload
        ),
        "fallback reads the selected preset entityClass"
    );
    assert!(
        has(&direct_use, [u64::from(LATER), 12], SourceUseRole::Payload),
        "the direct override is the actual local reference"
    );
    assert!(
        !has(
            &direct_use,
            [u64::from(DEPENDENCY), 1],
            SourceUseRole::Payload
        ),
        "the direct origin excludes the preset fallback"
    );

    Ok(())
}

fn assert_mining_sources(catalog: &Producer) -> TestResult {
    for (leaf, ordinal) in [
        ("mineableCompositionGuid", 3),
        ("miningGlobalParamsGuid", 4),
    ] {
        let fallback_use = cell_uses(catalog, 0, leaf, true)?;
        assert!(
            has(&fallback_use, [FALLBACK_INDEX, 1], SourceUseRole::Selector),
            "{leaf} retains the earlier null component in the actual selector prefix"
        );
        assert!(
            has(
                &fallback_use,
                [FALLBACK_INDEX, ordinal],
                SourceUseRole::Payload
            ),
            "{leaf} uses the leaf from the first matching component"
        );
        assert!(
            !has(
                &fallback_use,
                [FALLBACK_INDEX, ordinal + 3],
                SourceUseRole::Payload
            ),
            "{leaf} excludes the later matching component"
        );
        let direct_use = cell_uses(catalog, 1, leaf, true)?;
        assert!(
            has(&direct_use, [DIRECT_INDEX, 0], SourceUseRole::Selector),
            "the direct Entity's empty component list proves absence"
        );
    }
    Ok(())
}

pub(super) fn assert_preset_failure(
    snapshot: &LootDefinitionSnapshot<'_>,
    catalog: &Producer,
    direct: bool,
) -> TestResult {
    let row = snapshot
        .sub_harvestable_multi_configs
        .first()
        .ok_or("present slot row")?;
    let index = usize::from(direct);
    assert_eq!(
        &serde_json::to_value(row)?,
        catalog
            .markers()
            .get(index)
            .ok_or("the same Full producer row")?,
        "the failed reference preserves the identical fields and markers"
    );
    catalog.assert_attempted_preset()?;
    for (leaf, complete) in [
        ("presetClassName", false),
        ("entityGuid", direct),
        ("mineableCompositionGuid", direct),
        ("miningGlobalParamsGuid", direct),
    ] {
        let path = FieldPath::parse(&format!("{SLOT}/harvestable/{leaf}"))?;
        let origin = row
            .field_origins
            .get(&path)
            .ok_or("immediate SDK dependency origin")?;
        assert_eq!(
            origin.source_set_complete(),
            complete,
            "{leaf} retains the dependency read state"
        );
        cell_uses(catalog, index, leaf, complete)?;
    }
    Ok(())
}

pub(super) fn assert_schema() -> TestResult {
    let schema = catalog_schema();
    let row = schema
        .pointer("/$defs/SubHarvestableMultiConfig")
        .ok_or("v3 slot-preset schema")?;
    let required = row
        .get("required")
        .and_then(Value::as_array)
        .ok_or("required row fields")?;
    assert!(
        required.iter().any(|name| name == "fieldOrigins"),
        "the row requires the immediate origin map"
    );
    let shape = schema
        .pointer("/$defs/FieldOrigin")
        .ok_or("canonical field-origin schema")?;
    for field in [
        "containsEncryptedSource",
        "sourceSetComplete",
        "sourceUsesRefs",
    ] {
        assert!(
            shape
                .get("properties")
                .and_then(|properties| properties.get(field))
                .is_some(),
            "the v3 map uses the canonical field-origin schema for {field}"
        );
    }
    Ok(())
}

pub(super) struct Producer {
    full: Value,
    markers: Value,
    summary: CatalogSummary,
}

impl Producer {
    pub(super) fn read(
        archive: &Archive,
        entry: &DataForgeEntry,
        options: CatalogOptions<'_>,
    ) -> TestResult<Self> {
        let producer = build_catalog_from(archive, entry, options.with_full_provenance())?;
        let (json, summary) = producer.into_parts();
        let full: Value = serde_json::from_slice(&json)?;
        let mut markers = full
            .pointer(DATASET)
            .ok_or("the Full slot presets")?
            .clone();
        project_full_value(&mut markers)?;
        Ok(Self {
            full,
            markers,
            summary,
        })
    }

    pub(super) const fn markers(&self) -> &Value {
        &self.markers
    }

    pub(super) fn assert_row_sources(
        &self,
        index: usize,
        row: &SubHarvestableMultiConfig<'_>,
    ) -> TestResult {
        for (path, origin) in row.field_origins.iter() {
            self.contributors(index, path, origin.source_set_complete())?;
        }
        Ok(())
    }

    fn contributors(
        &self,
        index: usize,
        field: &FieldPath,
        complete: bool,
    ) -> TestResult<Vec<&SourceUseDescription>> {
        let origin = self
            .full
            .pointer(DATASET)
            .and_then(|rows| rows.get(index))
            .and_then(|row| row.get("fieldOrigins"))
            .and_then(|fields| fields.get(field.as_str()))
            .ok_or("immediate Full field origin")?;
        assert_eq!(
            origin.get("sourceSetComplete").and_then(Value::as_bool),
            Some(complete),
            "{field:?} retains the dependency read state"
        );
        origin
            .get("sourceUsesRefs")
            .and_then(Value::as_array)
            .ok_or("Full field references")?
            .iter()
            .map(|reference| {
                let id = reference.as_str().ok_or("original use ID")?;
                let used = self
                    .summary
                    .source_inventory()
                    .iter_uses()
                    .find(|used| used.id().as_str() == id)
                    .ok_or("the original use resolves in the Full producer inventory")?;
                self.assert_encoded_use(used)?;
                assert_ne!(
                    used.role(),
                    SourceUseRole::Attempted,
                    "failed reads are outside field contributions"
                );
                Ok(used)
            })
            .collect()
    }

    fn assert_attempted_preset(&self) -> TestResult {
        let used = self
            .summary
            .source_inventory()
            .iter_uses()
            .find(|source| {
                source.role() == SourceUseRole::Attempted
                    && matches!(
                        source.location(),
                        SourceLocation::Subresource { namespace, indices, field }
                            if namespace == "dataforgeRecordBody" && field == "body"
                            && indices.as_slice() == [u64::from(DEPENDENCY)]
                    )
            })
            .ok_or("the Full producer records the actual failed preset body read")?;
        self.assert_encoded_use(used)
    }

    fn assert_encoded_use(&self, used: &SourceUseDescription) -> TestResult {
        assert_eq!(
            &serde_json::to_value(used)?,
            self.encoded_input("/provenance/uses", used.id().as_str())?,
            "the Full catalog wire preserves the original use, coordinate and role"
        );
        let inventory = self.summary.source_inventory();
        let physical = inventory
            .iter_sources()
            .find(|source| source.id() == used.source())
            .ok_or("the contributor's original physical source")?;
        for id in std::iter::once(physical.id()).chain(physical.ancestors()) {
            let source = inventory
                .iter_sources()
                .find(|source| source.id() == id)
                .ok_or("closed original physical ancestry")?;
            assert_eq!(
                &serde_json::to_value(source)?,
                self.encoded_input("/provenance/sources", id.as_str())?,
                "the Full wire retains physical identity, ancestry and encryption"
            );
        }
        Ok(())
    }

    fn encoded_input(&self, path: &str, id: &str) -> TestResult<&Value> {
        self.full
            .pointer(path)
            .and_then(Value::as_array)
            .and_then(|rows| {
                rows.iter()
                    .find(|row| row.get("id").and_then(Value::as_str) == Some(id))
            })
            .ok_or_else(|| format!("missing encoded input {id} at {path}").into())
    }
}

fn cell_uses<'catalog>(
    catalog: &'catalog Producer,
    index: usize,
    leaf: &str,
    complete: bool,
) -> TestResult<Vec<&'catalog SourceUseDescription>> {
    let pointer = FieldPath::parse(&format!("{SLOT}/harvestable/{leaf}"))?;
    catalog.contributors(index, &pointer, complete)
}

fn has(uses: &[&SourceUseDescription], coordinate: [u64; 2], role: SourceUseRole) -> bool {
    uses.iter().any(|source| source.role() == role && matches!(
        source.location(),
        SourceLocation::Subresource { namespace, indices, field }
            if namespace == "dataforgeValue" && indices.as_slice() == coordinate && field == "$value"
    ))
}

pub(super) fn assert_local_origins(
    row: &SubHarvestableMultiConfig<'_>,
    catalog: &Producer,
) -> TestResult {
    use SourceUseRole::{Payload, Selector};

    let [tagged] = row.tagged_configs.as_slice() else {
        return Err("one tagged config".into());
    };
    let [slot] = tagged.sub_harvestables.as_slice() else {
        return Err("one retained original slot".into());
    };
    assert_eq!(
        (slot.setup_guid, slot.respawn_time_multiplier),
        (None, None),
        "an explicitly null Reference and an undeclared field both project to null"
    );

    for (leaf, ordinal, field, role) in [
        ("relativeProbability", 10, "$value", Payload),
        ("relativeProbability", 7, "$value", Selector),
        ("relativeProbability", 8, "$value", Selector),
        ("setupGuid", 11, "$value", Selector),
        ("respawnTimeMultiplier", 8, "$fields", Selector),
        ("harvestable/presetGuid", 9, "$value", Payload),
    ] {
        let path = FieldPath::parse(&format!("{SLOT}/{leaf}"))?;
        let origin = row.field_origins.get(&path).ok_or("local field origin")?;
        assert!(
            origin.source_set_complete(),
            "{leaf} has complete local inputs"
        );
        let found = catalog.contributors(0, &path, true)?.iter().any(|source| {
            source.role() == role
                && matches!(
                    source.location(),
                    SourceLocation::Subresource { namespace, indices, field: actual }
                        if namespace == "dataforgeValue"
                            && indices.as_slice() == [u64::from(EARLIER), ordinal]
                            && actual == field
                )
        });
        assert!(
            found,
            "{leaf} observes {field} of original ordinal {ordinal}"
        );
    }
    Ok(())
}
