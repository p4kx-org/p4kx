// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use p4kx_assembly::{LoadoutRecordReader, LoadoutResolver};
use p4kx_extraction::{CancelToken, DataForgeError, Record, RecordTree};
use p4kx_testkit::{DataForgeBuilder, TestEntity, TestInstance, TestValue, entity_schema};

use super::{AlignmentOwnerCache, AlignmentRole, CachedAlignment, DirectAlignment};
use crate::CatalogError;
use crate::build::original_input::ship_pool_test_input;
use crate::catalog_projection::{CatalogProjection, CatalogTextRegistry};
use crate::catalog_v3::catalog_item_alignment::AlignmentOptions;
use crate::loadout::alignment::AlignmentLookup;
use crate::texts::{TextSources, Texts};

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct CountedRecords(AtomicUsize);

impl LoadoutRecordReader for CountedRecords {
    fn read<'read>(
        &'read self,
        record: &Record<'read>,
    ) -> Result<Option<Arc<RecordTree<'read>>>, DataForgeError> {
        self.0.fetch_add(1, Ordering::Relaxed);
        record.tree().map(|tree| Some(Arc::new(tree)))
    }
}

#[test]
fn repeated_port_links_skip_projection_and_keep_original_conversion_sources() -> TestResult {
    let bytes = fixture();
    ship_pool_test_input::with_input(&bytes, Vec::new(), |archive, _, forge, input| {
        let record = forge.record(0).ok_or("the port owner")?;
        let resolved = LoadoutResolver::new(forge).resolve(&record)?;
        let position = resolved
            .ports()
            .iter()
            .find(|port| port.name() == "fixture_slot")
            .and_then(|port| port.definition())
            .ok_or("the original physical port")?
            .position();
        let sources = TextSources::read_languages(archive, &[])?;
        let texts = Texts::parse(&sources)?;
        let registry = CatalogTextRegistry::default();
        let projection = CatalogProjection::new(&texts, input, &registry);
        assert_eq!(
            position.component_ordinal(),
            1,
            "the null Components slot stays physical"
        );
        assert_eq!(
            position.port_ordinal(),
            1,
            "the unnamed preceding port stays physical"
        );
        let options = AlignmentOptions::read(forge, None)?;
        let records = CountedRecords(AtomicUsize::new(0));
        let expected = DirectAlignment::new(&projection, None).port(position)?;
        let mut cache = AlignmentOwnerCache::new().with_ports();
        for _ in 0..2 {
            let mut direct =
                DirectAlignment::new(&projection, None).with_shared_inputs(&options, &records);
            let mut cached = CachedAlignment::new(&mut direct, &mut cache);
            assert_eq!(
                serde_json::to_value(cached.port(position)?)?,
                serde_json::to_value(&expected)?,
                "value and exact original Conversion origins"
            );
            assert_eq!(
                cached.dependencies().len(),
                1,
                "one independently reached role"
            );
            assert_eq!(
                cached.dependencies()[0].role,
                AlignmentRole::Port,
                "the dependency remains a Port read"
            );
        }
        assert_eq!(
            records.0.load(Ordering::Relaxed),
            1,
            "the second owner skips the real Record read and Port projection"
        );
        Ok(())
    })
}

#[test]
fn cached_port_lookup_still_obeys_cancellation() -> TestResult {
    let bytes = fixture();
    ship_pool_test_input::with_input(&bytes, Vec::new(), |archive, _, forge, input| {
        let record = forge.record(0).ok_or("the port owner")?;
        let resolved = LoadoutResolver::new(forge).resolve(&record)?;
        let position = resolved
            .ports()
            .iter()
            .find(|port| port.name() == "fixture_slot")
            .and_then(|port| port.definition())
            .ok_or("the original physical port")?
            .position();
        let sources = TextSources::read_languages(archive, &[])?;
        let texts = Texts::parse(&sources)?;
        let registry = CatalogTextRegistry::default();
        let projection = CatalogProjection::new(&texts, input, &registry);
        let mut cache = AlignmentOwnerCache::new().with_ports();
        let token = CancelToken::new();
        let mut direct = DirectAlignment::new(&projection, Some(&token));
        let mut cached = CachedAlignment::new(&mut direct, &mut cache);
        cached.port(position)?;
        token.cancel();
        assert!(
            matches!(cached.port(position), Err(CatalogError::Cancelled)),
            "a cache hit cannot bypass cancellation"
        );
        Ok(())
    })
}

fn fixture() -> Vec<u8> {
    entity_schema(DataForgeBuilder::new())
        .record(
            TestEntity::new(
                1,
                "FixturePortOwner",
                "libs/foundry/records/entities/scitem/ships/fixture_port.xml",
            )
            .component(TestValue::Null)
            .component(TestValue::Struct(
                TestInstance::new("SItemPortContainerComponentParams").value(
                    "Ports",
                    TestValue::Array(vec![port(""), port("fixture_slot")]),
                ),
            ))
            .record(),
        )
        .build()
}

fn port(name: &str) -> TestValue {
    TestValue::Struct(
        TestInstance::new("SItemPortDef")
            .value("Name", TestValue::text(name))
            .value("DisplayName", TestValue::text("@LOC_EMPTY")),
    )
}
