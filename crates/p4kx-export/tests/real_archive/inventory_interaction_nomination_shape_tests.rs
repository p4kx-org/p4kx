// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    ProvenanceMode,
};
use p4kx_extraction::{Archive, DataForgeEntry, RecordTree, TreeBuilder, Value as Original};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntry, TestInstance, TestRecord, TestStruct, TestType,
    TestValue,
};

use super::{COMPONENTS, MACHINE, TestResult};

const ENTITY: &str = "EntityClassDefinition";
const BASE: &str = "DataForgeComponentParams";
const CATEGORY: &str = "SInteractionStateType";
const OWNED: &str = "OwnedMachine";
const LABEL: &str = "owned-machine";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layout {
    Strong,
    Inline,
    Weak,
    Elsewhere,
}

impl Layout {
    fn storage(self) -> TestType {
        match self {
            Self::Inline => TestType::Class(MACHINE.to_owned()),
            Self::Weak => TestType::WeakPointer(BASE.to_owned()),
            Self::Strong | Self::Elsewhere => TestType::StrongPointer(BASE.to_owned()),
        }
    }

    fn element(self) -> TestValue {
        match self {
            Self::Strong | Self::Weak => TestValue::pointer(LABEL),
            Self::Inline => TestValue::Struct(machine()),
            Self::Elsewhere => TestValue::Null,
        }
    }

    fn external_owner(self) -> TestValue {
        match self {
            Self::Weak | Self::Elsewhere => TestValue::pointer(LABEL),
            Self::Strong | Self::Inline => TestValue::Null,
        }
    }

    const fn is_member(self) -> bool {
        matches!(self, Self::Strong | Self::Inline)
    }
}

#[test]
fn interaction_component_membership_follows_original_slots_across_array_storage() -> TestResult {
    for layout in [
        Layout::Strong,
        Layout::Inline,
        Layout::Weak,
        Layout::Elsewhere,
    ] {
        let folder = tempfile::tempdir()?;
        let path = folder.path().join("Data.p4k");
        ArchiveBuilder::new()
            .entry(TestEntry::stored(
                "Data/Game2.dcb",
                database(layout).build(),
            ))
            .write_to(&path)?;
        let archive = Archive::open(path)?;
        verify(&archive, layout)?;
    }
    Ok(())
}

fn verify(archive: &Archive, layout: Layout) -> TestResult {
    let entry = DataForgeEntry::read(archive)?;
    let forge = entry.open()?;
    let record = forge.record(0).ok_or("physical fixture owner")?;
    let ordinary = forge
        .pointer_probe(COMPONENTS, MACHINE)
        .ok_or("fixture Machine instances exist for every layout")?;
    let strict = forge
        .strict_pointer_probe(COMPONENTS, MACHINE)
        .ok_or("fixture Machine declaration exists for every layout")?;
    let mut trees = TreeBuilder::new();
    let ordinary_result = trees.holds(&ordinary, &record)?;
    let strict_result = trees.holds(&strict, &record)?;
    assert_eq!(
        ordinary_result, strict_result,
        "matching probes for {layout:?}"
    );
    assert_eq!(
        ordinary_result,
        layout == Layout::Strong,
        "a StrongPointer probe describes only its storage for {layout:?}"
    );
    let tree = trees.build(&record)?;
    physical_membership(&tree, layout)?;
    sdk_membership(archive, &entry, layout)
}

fn sdk_membership(archive: &Archive, entry: &DataForgeEntry, layout: Layout) -> TestResult {
    let session = CatalogQuerySession::from_entry(
        archive,
        entry,
        CatalogLanguageSelection::Selected(&[]),
        None,
    )?
    .with_provenance_mode(ProvenanceMode::MarkersOnly);
    session.with_interactions(CatalogRecordSelection::RecordIndex(0), None, |snapshot| {
        let coverage = snapshot.coverage();
        assert!(
            matches!(snapshot.availability(), DatasetAvailability::Available),
            "the SDK opens the selected dataset for {layout:?}"
        );
        assert!(
            coverage.unreadable_headers.is_empty() && coverage.unreadable_bodies.is_empty(),
            "the fixture owner remains readable for {layout:?}"
        );
        assert!(
            coverage.incomplete_fields.is_empty() && coverage.skipped_leftovers == 0,
            "the fixture owner is classified completely for {layout:?}"
        );
        assert_eq!(
            snapshot.rows().len(),
            usize::from(layout.is_member()),
            "only original owned Components slots are emitted for {layout:?}"
        );
        for row in snapshot.rows() {
            assert_eq!(
                row.owner().record_index().value(),
                Some(&0),
                "physical Record index"
            );
            assert_eq!(
                row.owner().component_ordinal().value(),
                Some(&0),
                "physical Component ordinal"
            );
            assert_eq!(
                row.source().source_type().value(),
                Some(&MACHINE),
                "authored Machine type"
            );
            assert_eq!(
                row.state_types()
                    .and_then(|states| states.value())
                    .map(Vec::is_empty),
                Some(true),
                "an empty declared StateTypes array remains present"
            );
            assert_eq!(
                row.source()
                    .source_type()
                    .origin()
                    .contains_encrypted_source(),
                Some(false),
                "the source marker describes the fixture Entry"
            );
        }
        Ok::<_, Box<dyn std::error::Error>>(())
    })?
}

fn physical_membership(tree: &RecordTree<'_>, layout: Layout) -> TestResult {
    let Some(Original::Array(components)) = tree.field(COMPONENTS) else {
        return Err("original fixture Components array".into());
    };
    let [component] = components.as_ref() else {
        return Err("exactly one original physical Components slot".into());
    };
    match (layout, component) {
        (Layout::Strong | Layout::Inline, Original::Struct(component)) => {
            assert_eq!(component.type_name(), MACHINE, "physical owned component");
        }
        (Layout::Weak, Original::Reference(target)) => {
            assert_eq!(
                target.record_index(),
                tree.record_index(),
                "WeakPointer owner Record"
            );
            assert_eq!(target.guid(), tree.guid(), "WeakPointer owner GUID");
            assert_eq!(
                target.type_name(),
                MACHINE,
                "WeakPointer source target type"
            );
            assert!(
                target.location().is_some(),
                "resolved original instance target"
            );
            verify_external_owner(tree)?;
        }
        (Layout::Elsewhere, Original::Null) => verify_external_owner(tree)?,
        _ => return Err("fixture source shape differs from its declared array storage".into()),
    }
    Ok(())
}

fn verify_external_owner(tree: &RecordTree<'_>) -> TestResult {
    let Some(Original::Struct(owner)) = tree.field(OWNED) else {
        return Err("original Machine instance is owned outside Components".into());
    };
    assert_eq!(owner.type_name(), MACHINE, "external owned source instance");
    Ok(())
}

fn database(layout: Layout) -> DataForgeBuilder {
    DataForgeBuilder::new()
        .version(8)
        .structure(
            TestStruct::new(ENTITY)
                .array(COMPONENTS, layout.storage())
                .field(OWNED, TestType::StrongPointer(BASE.to_owned())),
        )
        .structure(TestStruct::new(BASE))
        .structure(
            TestStruct::new(MACHINE)
                .parent(BASE)
                .array("StateTypes", TestType::Class(CATEGORY.to_owned())),
        )
        .structure(TestStruct::new(CATEGORY))
        .instance(LABEL, machine())
        .record(
            TestRecord::new(
                0x7D57,
                ENTITY,
                "EntityClassDefinition.FixtureInteractionArrayStorage",
                "libs/foundry/records/entities/scitem/fixture/interaction_array_storage.xml",
            )
            .value(COMPONENTS, TestValue::Array(vec![layout.element()]))
            .value(OWNED, layout.external_owner()),
        )
}

fn machine() -> TestInstance {
    TestInstance::new(MACHINE).value("StateTypes", TestValue::Array(Vec::new()))
}
