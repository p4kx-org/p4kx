// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{DataForge, EvidenceMode, SourceUses, TagTree};
use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct, TestType, TestValue};

use super::{TagConsumers, TagDependencies, read};
use crate::Kind;
use crate::build::original_input::OriginalCatalogInput;
use crate::build::original_input::test_support::{self, TestResult};
use crate::export_diagnostic::ExportDiagnosticCode;
use crate::export_ledger::SourceDisposition;
use crate::export_tag_read;

const ROOT: u128 = 1;
const LEAF: u128 = 2;
const MISSING: u128 = 3;
const DATABASE: u128 = 4;

fn bytes() -> Vec<u8> {
    DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new("Tag")
                .field("tagName", TestType::String)
                .field("legacyGUID", TestType::UInt32)
                .array("children", TestType::ReferenceTo("Tag".to_owned())),
        )
        .structure(
            TestStruct::new("TagDatabase").array("tags", TestType::ReferenceTo("Tag".to_owned())),
        )
        .record(tag(ROOT, "Root", &[LEAF, MISSING, LEAF]))
        .record(tag(LEAF, "Leaf", &[]))
        .record(tag(LEAF, "Shadow", &[]))
        .record(
            TestRecord::new(
                DATABASE,
                "TagDatabase",
                "TagDatabase.Roots",
                "tags/roots.xml",
            )
            .value("tags", TestValue::Array(vec![TestValue::Reference(ROOT)])),
        )
        .build()
}

fn tag(id: u128, name: &str, children: &[u128]) -> TestRecord {
    TestRecord::new(id, "Tag", format!("Tag.{name}"), format!("tags/{name}.xml"))
        .value("tagName", TestValue::text(name))
        .value("legacyGUID", TestValue::UInt32(0))
        .value(
            "children",
            TestValue::Array(children.iter().copied().map(TestValue::Reference).collect()),
        )
}

#[test]
fn canonical_tag_inspection_serves_independent_consumers() -> TestResult {
    test_support::with_input(&bytes(), |forge, input| {
        for (contracts, paints) in [(true, true), (false, true), (true, false), (false, false)] {
            let tags = read(forge, input, None, TagConsumers { contracts, paints })?;
            assert_eq!(
                tags.ledger.field_inspections.len(),
                4,
                "the four physical source bodies each have one whole-record inspection"
            );
            assert_eq!(
                tags.dependencies.is_some(),
                contracts,
                "contract observations follow the caller selection"
            );
            assert_eq!(
                tags.paint_dependencies.is_some(),
                paints,
                "paint observations follow the caller selection"
            );
            for (kind, dependencies) in [
                (Kind::Contracts, tags.dependencies),
                (Kind::Paints, tags.paint_dependencies),
            ] {
                if let Some(dependencies) = dependencies {
                    compare_consumer(forge, input, kind, tags.context.tree(), &dependencies)?;
                }
            }
        }
        Ok(())
    })
}

#[test]
fn contract_values_keep_tag_paths_and_diagnostics_without_receipts() -> TestResult {
    let sources = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
    test_support::with_field_sources(&bytes(), sources, |input| {
        let (context, dependencies) = super::read_contract_context(input.forge(), input, None)?;
        assert_eq!(context.evidence_counts(), (0, 0));
        assert_eq!(context.tree().len(), 2);
        assert_eq!(dependencies.ledger.sources.len(), 0);
        assert_ne!(dependencies.ledger.field_diagnostics.len(), 0);
        let location = super::read_context(input.forge(), input, None)?;
        assert_eq!(location.context.evidence_counts(), (0, 0));
        assert_eq!(location.context.tree().len(), context.tree().len());
        Ok(())
    })
}

#[test]
fn tag_values_register_failed_body_and_type_reads() -> TestResult {
    let mut source = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("Undeclared"))
        .structure(TestStruct::new("Tag").field("tagName", TestType::String))
        .record(
            TestRecord::new(ROOT, "Tag", "Tag.Root", "tags/root.xml").with_instance_index(u16::MAX),
        )
        .record(TestRecord::new(
            LEAF,
            "Undeclared",
            "Undeclared.Leaf",
            "tags/leaf.xml",
        ))
        .build();
    let token = b"Undeclared\0";
    let offset = source
        .windows(token.len())
        .position(|name| name == token)
        .ok_or("physical type name")?;
    *source.get_mut(offset).ok_or("first type name byte")? = 0xff;
    let uses = SourceUses::for_field_projection(EvidenceMode::ValuesOnly);
    test_support::with_field_sources(&source, uses, |input| {
        let uses = &input.origins().uses;
        let before = uses.registered_use_count()?;
        let read = super::read_context(input.forge(), input, None)?;
        assert_eq!(
            read.failures.len(),
            2,
            "both physical errors reach the caller"
        );
        let issues = read.context.tree().issues();
        assert_eq!(issues.unreadable(), 1, "the Tag body cannot be decoded");
        assert_eq!(issues.unclassified(), 1, "the type selector cannot be read");
        assert_eq!(
            uses.registered_use_count()?,
            before + 2,
            "only attempts require observations"
        );
        Ok(())
    })
}

#[test]
fn query_contexts_keep_catalog_paths_and_contract_relation_diagnostics() -> TestResult {
    test_support::with_input(&bytes(), |forge, input| {
        let catalog = read(forge, input, None, TagConsumers::default())?;
        let expected = serde_json::to_value(&catalog.rows.paths)?;
        let locations = super::read_context(forge, input, None)?;
        let (contracts, dependencies) = super::read_contract_context(forge, input, None)?;
        for context in [&locations.context, &contracts] {
            assert_eq!(context.evidence_counts(), (context.tree().len(), 1));
            assert_eq!(
                serde_json::to_value(context.path_rows(None)?)?,
                expected,
                "selected paths and their field evidence match the catalog"
            );
        }
        compare_consumer(
            forge,
            input,
            Kind::Contracts,
            contracts.tree(),
            &dependencies,
        )
    })
}

fn compare_consumer<'source>(
    forge: &'source DataForge<'source>,
    input: &OriginalCatalogInput<'_, 'source>,
    kind: Kind,
    shared_tree: &TagTree,
    dependencies: &TagDependencies<'source>,
) -> TestResult {
    assert!(
        std::ptr::eq(dependencies.tree.tree(), shared_tree),
        "the consumer resolves tags using the catalog's exact tree"
    );
    assert!(
        dependencies.ledger.field_inspections.is_empty(),
        "one canonical inspection serves both outputs"
    );
    let expected = export_tag_read::read(forge, kind, Some(input), None)?;
    assert_eq!(
        dependencies.failures, expected.failures,
        "all original tag failures stay with the consumer"
    );
    assert_eq!(
        dependencies.ledger.sources, expected.ledger.sources,
        "the same physical reads and skips count against the consumer"
    );
    assert_eq!(
        dependencies.ledger.field_diagnostics, expected.ledger.field_diagnostics,
        "the same original relation findings count against the consumer"
    );
    assert!(
        dependencies
            .ledger
            .sources
            .iter()
            .any(|source| source.disposition == SourceDisposition::SkippedAfterRead),
        "a duplicate physical Tag contributes the original skip outcome"
    );
    assert!(
        dependencies
            .ledger
            .field_diagnostics
            .iter()
            .any(|diagnostic| diagnostic.code == ExportDiagnosticCode::DanglingReference),
        "the original dangling child occurrence produces a dependency diagnostic"
    );
    for diagnostic in &dependencies.ledger.field_diagnostics {
        for example in &diagnostic.examples {
            example.body()?.check_record_owner(example.subject())?;
        }
    }
    Ok(())
}
