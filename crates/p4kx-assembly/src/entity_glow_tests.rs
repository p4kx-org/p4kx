// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::{
    Archive, Assessment, DataForge, DataForgeEntry, EvidenceMode, EvidenceStatus,
};
use p4kx_model::MaterialStatus;
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestModel, TestNode, TestRecord,
    TestStruct, TestType, TestValue, entity_schema,
};

use crate::{ArchiveModels, Assembly, AssemblyOptions, LoadoutResolver, ModelProvider};

use super::{
    Binding, EntityGlow, EntityGlowBindingError, EntityGlowValues, GlowEffectKind, GlowSelection,
};

const MODEL: &str = "Objects/Test/glow.cgf";
const ENTITY: &str = "EntityClassDefinition";
const EFFECTS: &str = "SEntityComponentEffects";

type TestResult = Result<(), Box<dyn Error>>;

#[test]
fn exact_source_binding_retains_disabled_links_duplicate_node_names_and_original_primitive_slots()
-> TestResult {
    let folder = tempfile::tempdir()?;
    let p4k = folder.path().join("Data.p4k");
    let model = model("Other");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(r"Data\Game2.dcb", database()))
        .entry(TestEntry::stored(format!("Data/{MODEL}"), model.cgf()))
        .entry(TestEntry::stored(
            "Data/Objects/Test/glow.cgfm",
            model.cgfm(),
        ))
        .write_to(&p4k)?;
    let archive = Archive::open(&p4k)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let mut resolver = LoadoutResolver::new(&forge).with_forge_entry(&entry);
    let record = resolver.entities().find("SyntheticGlow")?;
    let tree = resolver.resolve(&record)?;
    let models = ArchiveModels::new(&archive).with_model_node_sources();
    let assembly = Assembly::build(&tree, &models, &AssemblyOptions::default())?;
    let glow = assembly.entity_glow(0, &entry, &forge)?;
    let [tag, trigger] = glow.links.as_slice() else {
        return Err("two independent original links".into());
    };
    assert_eq!(
        tag.kind,
        GlowEffectKind::Tag,
        "the disabled tag is retained"
    );
    assert_eq!(tag.group_enabled, Some(false), "source enablement");
    assert_eq!(tag.effect_enabled, Some(false), "effect enablement");
    assert_eq!(
        tag.selector.as_deref(),
        Some("DRAWABLE"),
        "authored names stay unchanged"
    );
    assert_eq!(
        tag.selector_origin
            .as_ref()
            .and_then(p4kx_extraction::FieldOrigin::contains_encrypted_source),
        Some(false),
        "unambiguously Plain DataForge selector evidence",
    );
    assert_eq!(
        trigger.kind,
        GlowEffectKind::Trigger,
        "no merging separate contributions"
    );
    verify_named_subset(&tag.selection)?;
    let values = assembly.entity_glow_values(0, &entry, &forge)?;
    verify_values(&values, &glow)?;
    let another_entry = DataForgeEntry::read(&archive)?;
    verify_identity(&assembly, &another_entry, &forge);
    Ok(())
}

fn verify_values(values: &EntityGlowValues, glow: &EntityGlow<'_>) -> TestResult {
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "no model source report"
    );
    assert_eq!(
        values.links.len(),
        glow.links.len(),
        "all independent links"
    );
    for (plain, checked) in values.links.iter().zip(&glow.links) {
        assert_eq!(plain.kind, checked.kind, "same authored array");
        assert_eq!(plain.selector, checked.selector, "same selector");
        assert_eq!(
            plain.group_enabled, checked.group_enabled,
            "same group flag"
        );
        assert_eq!(
            plain.effect_enabled, checked.effect_enabled,
            "same effect flag"
        );
        assert!(
            matches!(plain.selector_origin, EvidenceStatus::Unassessed),
            "no selector attribution"
        );
        let (GlowSelection::Bound(rows), GlowSelection::Bound(expected)) =
            (&plain.selection, &checked.selection)
        else {
            return Err("both selectors must bind".into());
        };
        assert_eq!(rows.len(), expected.len(), "same selected subsets");
        for (row, selected) in rows.iter().zip(expected) {
            assert!(
                matches!(
                    row.node_name_evidence(),
                    Assessment::Skipped {
                        evidence: EvidenceStatus::Unassessed
                    }
                ),
                "no name attribution"
            );
            assert_eq!(row.node, selected.node, "same node selection");
            assert_eq!(row.indices, selected.indices, "same index range");
            assert_eq!(row.material, selected.material, "same material selection");
        }
    }
    Ok(())
}

fn verify_identity(assembly: &Assembly, another_entry: &DataForgeEntry, forge: &DataForge<'_>) {
    assert!(
        matches!(
            assembly.entity_glow_values(0, another_entry, forge),
            Err(EntityGlowBindingError::SourceIdentity)
        ),
        "unassessed reads must check the assembly owner"
    );
    assert!(
        matches!(
            assembly.entity_glow(0, another_entry, forge),
            Err(EntityGlowBindingError::SourceIdentity)
        ),
        "matching decoded bytes do not authorize a different input owner"
    );
}

#[test]
fn checked_selection_needs_no_type_context() {
    use crate::GlowSelection::Bound;

    let fallback = GlowSelection::Absent;
    assert!(!matches!(fallback, Bound(_)), "no selector");
}

#[test]
fn repeated_original_names_remain_ambiguous_even_when_one_has_no_subsets() -> TestResult {
    let folder = tempfile::tempdir()?;
    let p4k = folder.path().join("Data.p4k");
    let model = model("drawable");
    ArchiveBuilder::new()
        .entry(TestEntry::stored(format!("Data/{MODEL}"), model.cgf()))
        .entry(TestEntry::stored(
            "Data/Objects/Test/glow.cgfm",
            model.cgfm(),
        ))
        .write_to(&p4k)?;
    let archive = Archive::open(&p4k)?;
    let loaded = ArchiveModels::new(&archive)
        .with_model_node_sources()
        .model(MODEL, 0)?;
    let binding = Binding::of(
        Some(&loaded.model),
        &MaterialStatus::Unnamed,
        &loaded.archive_sources,
    );
    assert_eq!(
        binding.select(Some("DRAWABLE"), EvidenceMode::Checked),
        GlowSelection::Ambiguous { nodes: vec![1, 2] },
        "matching node identities stay distinct",
    );
    assert!(
        matches!(
            binding.select(Some("*"), EvidenceMode::Checked),
            GlowSelection::Bound(_)
        ),
        "wildcard addresses the direct owner"
    );
    assert_eq!(
        binding.select(Some("missing"), EvidenceMode::Checked),
        GlowSelection::Unmatched,
        "no fuzzy match"
    );
    assert_eq!(
        binding.select(None, EvidenceMode::Checked),
        GlowSelection::Absent,
        "absence remains explicit"
    );
    assert_eq!(
        binding.select(Some("root"), EvidenceMode::Checked),
        GlowSelection::NoDrawableSubsets,
        "a named empty root cannot supply geometry"
    );
    Ok(())
}

fn verify_named_subset(selection: &GlowSelection) -> TestResult {
    let GlowSelection::Bound(rows) = selection else {
        return Err("actual model node must be bound".into());
    };
    assert_eq!(rows.len(), 2, "the fixture's two drawable material subsets");
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(row.node, 1, "observed owning node");
        assert_eq!(row.lod, 0, "selected model level");
        assert_eq!(row.subset, index, "physical subset position");
        assert!(
            matches!(row.node_name_evidence(), Assessment::Checked(Some(_))),
            "checked name range"
        );
        assert!(
            row.node_name_source.is_some(),
            "retained original NMC name coordinates"
        );
        assert_eq!(
            row.material.source_slot,
            u16::try_from(index + 1)?,
            "source material ID"
        );
    }
    Ok(())
}

fn model(last_name: &str) -> TestModel {
    let identity = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
    ];
    let node = |name: &str, parent, kind| TestNode {
        name: name.to_owned(),
        parent,
        local: identity,
        kind,
    };
    TestModel::cube().with_nodes(vec![
        node("root", None, 0),
        node("Drawable", Some(0), 0),
        node(last_name, Some(0), 2),
    ])
}

fn database() -> Vec<u8> {
    let geometry = value(
        TestInstance::new("SGeometryResourceParams").value(
            "Geometry",
            value(
                TestInstance::new("SGeometryNodeParams").value(
                    "Geometry",
                    value(
                        TestInstance::new("SGeometryDataParams").value(
                            "Geometry",
                            value(
                                TestInstance::new("GlobalResourceGeometry")
                                    .value("path", TestValue::text(MODEL)),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    );
    let field = |name: &str| TestType::Class(name.to_owned());
    entity_schema(DataForgeBuilder::new())
        .structure(
            TestStruct::new(EFFECTS)
                .parent("DataForgeComponentParams")
                .field("entityEffects", field("Effects")),
        )
        .structure(TestStruct::new("Effects").field("materialEffects", field("MaterialEffects")))
        .structure(
            TestStruct::new("MaterialEffects")
                .field("enabled", TestType::Bool)
                .array("tagEffects", field("Effect"))
                .array("triggerEffects", field("Effect")),
        )
        .structure(
            TestStruct::new("Effect")
                .field("enabled", TestType::Bool)
                .array("propertyLinks", field("PropertyLink")),
        )
        .structure(
            TestStruct::new("PropertyLink")
                .field("materialProperty", TestType::String)
                .field("subMeshName", TestType::String),
        )
        .record(
            TestRecord::new(
                42,
                ENTITY,
                "EntityClassDefinition.SyntheticGlow",
                "synthetic.xml",
            )
            .value("Components", TestValue::Array(vec![geometry, effects()])),
        )
        .build()
}

fn effects() -> TestValue {
    let effect = |selector: &str, enabled: bool| {
        value(
            TestInstance::new("Effect")
                .value("enabled", TestValue::Bool(enabled))
                .value(
                    "propertyLinks",
                    TestValue::Array(vec![value(
                        TestInstance::new("PropertyLink")
                            .value("materialProperty", TestValue::text("Glow"))
                            .value("subMeshName", TestValue::text(selector)),
                    )]),
                ),
        )
    };
    let groups = value(
        TestInstance::new("MaterialEffects")
            .value("enabled", TestValue::Bool(false))
            .value(
                "tagEffects",
                TestValue::Array(vec![effect("DRAWABLE", false)]),
            )
            .value("triggerEffects", TestValue::Array(vec![effect("*", true)])),
    );
    value(TestInstance::new(EFFECTS).value(
        "entityEffects",
        value(TestInstance::new("Effects").value("materialEffects", groups)),
    ))
}

fn value(instance: TestInstance) -> TestValue {
    TestValue::Struct(instance)
}
