// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::Archive;
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestChunkFile, TestContainer, TestElement, TestEntry,
    TestStruct,
};
use rayon::ThreadPoolBuilder;

use super::{FIRST, INVENTORY, SECOND, TestResult, entity, metadata};
use crate::build::original_input::test_support;
use crate::catalog_queries::ArchiveValuesOnly;
use crate::catalog_queries::shops::{self, ShopInventorySelection, ShopResolutionSelection};
use crate::catalog_read::original::{EntryCapture, with_entry_capture};
use crate::export_ledger::{ExportLedger, SourceDisposition};
use crate::shop_containers::{Component, Containers, Inventory};
use crate::shop_inventories::{Inventories, ItemList};
use crate::shop_inventory_path::InventoryStem;
use crate::shop_prefabs::Prefabs;
use crate::starmap_index::Index;
use crate::starmap_parse::{self, Body, DescriptorScope};
use crate::{CatalogError, ExportAccountingError};

const MISSING: &str = "a0000000-0000-4000-8000-000000000003";
const CONFLICT: &str = "a0000000-0000-4000-8000-000000000004";
const UNOWNED: &str = "a0000000-0000-4000-8000-000000000005";
const BARE: &str = "a0000000-0000-4000-8000-000000000006";

#[path = "shop_archive_projection_tests.rs"]
mod archive_projection;

fn compare(
    entries: Vec<TestEntry>,
    check: impl FnOnce(&Archive, &EntryCapture<'_>, &EntryCapture<'_>) -> Result<(), CatalogError>
    + Send,
) -> TestResult {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("shops.p4k");
    let database = DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new("FixtureEmpty"));
    let mut builder = ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .entry(TestEntry::stored(format!("Data/{INVENTORY}"), Vec::new()));
    for entry in entries {
        builder = builder.entry(entry);
    }
    builder.write_to(&path)?;
    let archive = Archive::open(path)?;
    let pool = ThreadPoolBuilder::new().num_threads(1).build()?;
    pool.install(|| {
        test_support::with_archive_values(&archive, |input| {
            with_entry_capture(&archive, |checked| {
                check(&archive, &EntryCapture::for_input(input), checked)
            })
        })
    })?;
    Ok(())
}

#[test]
fn empty_inventory_keeps_the_verified_read_without_optional_observations() -> TestResult {
    compare(Vec::new(), |archive, values, checked| {
        let stem = InventoryStem::accounting("fixture");
        let read = |capture: &EntryCapture<'_>| {
            let mut ledger = ExportLedger::default();
            let (mut inventories, count) = Inventories::prepare_shop(
                archive,
                Some(stem.as_str()),
                capture,
                &mut ledger,
                None,
            )?;
            assert_eq!(count, 1, "one physical inventory read");
            inventories.items(&stem, &mut ledger)
        };
        let before = EntryCapture::optional_observation_count();
        let observed = read(values)?;
        assert!(
            matches!(observed, ItemList::EmptySource(_)),
            "verified empty source"
        );
        assert_eq!(
            EntryCapture::optional_observation_count(),
            before,
            "no conversion proof"
        );
        assert_eq!(read(checked)?, observed, "same compatibility result");
        assert!(
            EntryCapture::optional_observation_count() > before,
            "checked empty payload"
        );
        Ok(())
    })
}

fn declaration(attribute: &str, path: &str) -> TestEntry {
    let component = || TestElement::new("EntityComponentShop");
    let entities = TestElement::new("Entities")
        .child(
            entity(FIRST).child(
                component()
                    .attribute(attribute, path)
                    .attribute("offlineInventoryXMLName", "unsupported.csv"),
            ),
        )
        .child(entity(SECOND).child(component().attribute("offlineInventoryJSON", "")))
        .child(entity(BARE).child(component()))
        .child(
            entity(CONFLICT).child(
                component()
                    .attribute("offlineInventoryJSON", INVENTORY)
                    .attribute("offlineInventoryXMLName", "other.xml"),
            ),
        )
        .child(entity(UNOWNED).child(component().attribute("offlineInventoryJSON", INVENTORY)));
    let soc = TestChunkFile::crch()
        .chunk(0x0004, 3, entities.to_xml().into_bytes())
        .bytes();
    let container = TestContainer::new()
        .entry(TestEntry::stored(
            "metadata/entitycomponentshop.xml",
            metadata(&[FIRST, SECOND, MISSING, CONFLICT, BARE]),
        ))
        .entry(TestEntry::stored("fixture.soc", soc));
    TestEntry::stored(
        "Data/ObjectContainers/PU/Shops/food/fixture.socpak",
        container.build(),
    )
}

fn registry(entity: &str) -> TestEntry {
    let shop = TestElement::new("ShopBackup")
        .attribute("ID", format!("{UNOWNED},{entity}"))
        .attribute("SuperName", "Root,Terminal");
    let layer = TestElement::new("LayerBackup").child(TestElement::new("ShopBackups").child(shop));
    let registry =
        TestElement::new("BackupData").child(TestElement::new("LayerBackups").child(layer));
    TestEntry::stored(crate::shops::REGISTRY, registry.to_xml())
}

#[test]
fn archive_inventory_values_skip_optional_observations_in_both_projections() -> TestResult {
    let entries = vec![
        registry(FIRST),
        declaration("offlineInventoryJSON", &format!("{INVENTORY}n")),
        TestEntry::stored(
            "Data/Scripts/ShopInventories/other.json",
            r#"{"Inventory":[]}"#,
        ),
    ];
    compare(entries, |archive, _, _| {
        let view = ArchiveValuesOnly::new(archive);
        let before = EntryCapture::optional_observation_count();
        let definitions = view.read_shop_inventories(ShopInventorySelection::All, None)?;
        let resolutions =
            view.read_shop_inventory_resolutions(ShopResolutionSelection::All, None)?;
        assert_eq!(definitions.rows.len(), 2, "empty and parsed documents");
        assert_eq!(
            resolutions.inventory_payloads,
            Some(1),
            "corrected declaration"
        );
        assert_eq!(
            EntryCapture::optional_observation_count(),
            before,
            "no field observations for documents or candidates"
        );
        let checked =
            shops::read_shop_inventory_resolutions(archive, ShopResolutionSelection::All, None)?;
        assert_eq!(checked.rows.len(), resolutions.rows.len(), "same placement");
        let after = EntryCapture::optional_observation_count();
        assert!(after > before, "checked candidate observations");
        let checked = shops::read_shop_inventories(archive, ShopInventorySelection::All, None)?;
        assert_eq!(checked.rows.len(), definitions.rows.len(), "same documents");
        assert!(
            EntryCapture::optional_observation_count() > after,
            "checked tokens"
        );
        Ok(())
    })
}

fn failed(ledger: &ExportLedger) -> usize {
    ledger
        .entries
        .iter()
        .filter(|entry| entry.disposition == SourceDisposition::ProjectionFailed)
        .count()
}

#[test]
fn repaired_and_rejected_declarations_keep_component_decisions_and_failures() -> TestResult {
    let soc = declaration("offlineInventoryJSON", &format!("{INVENTORY}n"));
    compare(vec![soc], |archive, values, checked| {
        let before = EntryCapture::optional_observation_count();
        let observed = Containers::read(archive, None, values.into())?;
        assert_eq!(
            EntryCapture::optional_observation_count(),
            before,
            "no target selector"
        );
        let original = Containers::read(archive, None, checked.into())?;
        assert!(
            EntryCapture::optional_observation_count() > before,
            "checked selectors"
        );
        assert_eq!(observed.rejected, 1, "unowned declaration");
        assert_eq!(observed.rejected, original.rejected, "same rejection count");
        assert_eq!(failed(&observed.ledger), 1, "SOC projection failure");
        assert_eq!(
            failed(&observed.ledger),
            failed(&original.ledger),
            "same failures"
        );
        check_components(&observed, &original)
    })
}

fn check_components(observed: &Containers, original: &Containers) -> Result<(), CatalogError> {
    for (entity, expected) in [
        (FIRST, Inventory::One("fixture")),
        (SECOND, Inventory::None),
        (BARE, Inventory::None),
        (MISSING, Inventory::Unknown),
        (CONFLICT, Inventory::Ambiguous),
    ] {
        assert_eq!(
            observed.inventory(entity),
            expected,
            "expected component decision"
        );
        assert_eq!(
            observed.inventory(entity),
            original.inventory(entity),
            "same decision"
        );
        let (parts, reduced) = observed
            .inventory_observations(entity)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let (_, retained) = original
            .inventory_observations(entity)
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        assert!(
            parts.iter().all(|part| !matches!(part,
                Component::File(stem) if !stem.declarations().is_empty())),
            "no file declarations"
        );
        assert!(
            reduced.conflict_paths.is_empty()
                && reduced.rejected.is_empty()
                && reduced.no_file.is_empty()
                && reduced.unscanned.is_empty(),
            "no auxiliary paths"
        );
        assert!(
            !retained.conflict_paths.is_empty()
                || !retained.rejected.is_empty()
                || !retained.no_file.is_empty()
                || !retained.unscanned.is_empty(),
            "checked paths"
        );
    }
    Ok(())
}

#[test]
fn repair_requires_the_structured_attribute_and_unique_target_in_both_modes() -> TestResult {
    let suffix = format!("{INVENTORY}n");
    for entries in [
        vec![declaration("offlineInventory", &suffix)],
        vec![
            declaration("offlineInventoryJSON", &suffix),
            TestEntry::stored("Data/Scripts/ShopInventories/fixture.xml", ""),
        ],
    ] {
        compare(entries, |archive, values, checked| {
            for capture in [values, checked] {
                let containers = Containers::read(archive, None, capture.into())?;
                assert_eq!(
                    containers.inventory(FIRST),
                    Inventory::Unknown,
                    "no guessed target"
                );
            }
            Ok(())
        })?;
    }
    Ok(())
}

#[test]
fn rejected_prefab_keeps_projection_failure_without_the_path_collection() -> TestResult {
    let component = TestElement::new("EntityComponentShop")
        .attribute("offlineInventoryJSON", "unsupported.csv");
    let object = TestElement::new("Object")
        .attribute("Type", "Entity")
        .attribute("Id", "{9730AC77-4077-4DCE-B700-273B6B917450}")
        .child(TestElement::new("PropertiesDataCore").child(component));
    let entry = TestEntry::stored("Data/Prefabs/Shops/fixture.xml", object.to_xml());
    compare(vec![entry], |archive, values, checked| {
        let observed = Prefabs::read(archive, None, values.into())?;
        let original = Prefabs::read(archive, None, checked.into())?;
        assert!(observed.rejected.is_empty(), "no rejected path retained");
        assert_eq!(original.rejected.len(), 1, "checked rejected path");
        assert_eq!(failed(&observed.ledger), 1, "prefab projection failure");
        assert_eq!(
            failed(&observed.ledger),
            failed(&original.ledger),
            "same failures"
        );
        Ok(())
    })
}

fn descriptor(name: &str) -> TestEntry {
    let child = TestElement::new("Child")
        .attribute("pos", "1,0,0")
        .attribute("entityName", name)
        .attribute("starMapRecord", FIRST);
    let root = TestElement::new("ObjectContainer")
        .child(TestElement::new("ChildObjectContainers").child(child));
    let container =
        TestContainer::new().entry(TestEntry::stored(format!("{name}.xml"), root.to_xml()));
    TestEntry::stored(format!("{name}.socpak"), container.build())
}

#[test]
fn positive_shop_name_quota_selects_the_first_physical_descriptor() -> TestResult {
    compare(
        vec![descriptor("alpha"), descriptor("beta")],
        |archive, values, checked| {
            let index = Index::new(archive);
            let mut roots = index.by_path.values().copied().collect::<Vec<_>>();
            roots.sort_unstable();
            let &[first, second] = roots.as_slice() else {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            };
            for capture in [checked, values] {
                let scope = DescriptorScope::ShopNames(capture.source_uses().evidence_mode());
                for order in [[second, first], [first, second]] {
                    let read = starmap_parse::read_all_scoped(
                        archive,
                        &index,
                        &order,
                        None,
                        (Some(1), scope),
                        capture,
                    )?;
                    for (entry, expected) in [(first, 1), (second, 0)] {
                        let Some(Body::Parsed { root, .. }) = read.bodies.get(&entry) else {
                            return Err(ExportAccountingError::ConflictingSourceDatum.into());
                        };
                        assert_eq!(root.children.len(), expected, "stable child admission");
                        assert_eq!(root.truncated, expected == 0, "quota exhaustion");
                    }
                }
            }
            Ok(())
        },
    )
}
