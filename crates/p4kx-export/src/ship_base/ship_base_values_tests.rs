// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::time::UNIX_EPOCH;

use p4kx_extraction::{Archive, DataForgeEntry, FieldPath, SourceLocation, SourceUseRole};
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry};
use rayon::{ThreadPool, ThreadPoolBuilder};

use super::{ArchiveValuesOnly, ShipBaseOptions, ShipBaseValues};
use crate::build::original_input::test_support;
use crate::catalog_read::original::{EntryCapture, OriginalValueFact};

const FOLDER: &str = "libs/foundry/records/entities/spaceships";
const VEHICLE: &str = "Scripts/Entities/Vehicles/Implementations/Xml/ACME_Hull.xml";
const XML: &[u8] = br#"<Vehicle><Parts>
    <Part name="hull" class="Animated" mass="21" damageMax="32"/>
</Parts></Vehicle>"#;

fn database() -> Vec<u8> {
    let owner = |guid, name| TestEntity::new(guid, name, format!("{FOLDER}/{name}.xml"));
    p4kx_testkit::entity_schema(DataForgeBuilder::new())
        .record(owner(2, "ACME_Hull").vehicle(VEHICLE, "").size(3).record())
        .record(owner(1, "ACME_Alias").physics_mass(400.0).record())
        .record(owner(2, "ACME_Other").size(4).record())
        .record(owner(3, "ACME_Zulu").record().with_instance_index(u16::MAX))
        .record(
            owner(4, "ACME_Alpha")
                .record()
                .with_instance_index(u16::MAX),
        )
        .record(owner(5, "ACME_Header").record())
        .build()
}

#[test]
fn aliases_and_failures_survive_without_field_observations() -> Result<(), Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    let mut bytes = database();
    test_support::corrupt_filename(&mut bytes, 5)?;
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", bytes))
        .entry(TestEntry::stored(format!("Data/{VEHICLE}"), XML))
        .write_to(&path)?;
    let archive = Archive::open(path)?;
    let entry = DataForgeEntry::read(&archive)?;
    let options = ShipBaseOptions::new(UNIX_EPOCH);
    let pool = ThreadPoolBuilder::new().num_threads(1).build()?;
    let values = pool.install(|| {
        let fields = OriginalValueFact::observation_count();
        let entries = EntryCapture::optional_observation_count();
        let result = ArchiveValuesOnly::new(&archive).read_ship_base_from(&entry, &options);
        assert_eq!(
            OriginalValueFact::observation_count(),
            fields,
            "no Record observations"
        );
        assert_eq!(
            EntryCapture::optional_observation_count(),
            entries,
            "no XML observations"
        );
        result
    })?;
    let positions: Vec<_> = values.rows.iter().map(|row| row.record_index).collect();
    assert_eq!(
        positions,
        [1, 0, 2],
        "GUID order preserves both physical aliases"
    );
    assert_eq!(
        values
            .rows
            .get(1)
            .and_then(|row| row.base.mass.as_ref())
            .map(|mass| mass.parts),
        Some(1),
        "XML reached"
    );
    check_observations(&pool, &archive, &entry, &options, &values)
}

fn check_observations(
    pool: &ThreadPool,
    archive: &Archive,
    entry: &DataForgeEntry,
    options: &ShipBaseOptions<'_>,
    values: &ShipBaseValues,
) -> Result<(), Box<dyn Error>> {
    let checked = pool.install(|| {
        let fields = OriginalValueFact::observation_count();
        let entries = EntryCapture::optional_observation_count();
        let result = crate::build_ship_base_from(archive, entry, options)?;
        assert!(
            OriginalValueFact::observation_count() > fields,
            "checked Record observations"
        );
        assert!(
            EntryCapture::optional_observation_count() > entries,
            "checked XML observations"
        );
        Ok::<_, crate::ShipBaseError>(result)
    })?;
    let (_, evidence) = checked
        .rows_with_evidence()
        .find(|(_, evidence)| evidence.record_index() == 0)
        .ok_or("physical ship with the vehicle XML")?;
    let mass = evidence
        .field_origins()
        .get(&FieldPath::parse("/mass/kg")?)
        .ok_or("mass origin")?;
    assert!(
        checked.provenance()?.iter_uses().any(|used| {
            mass.source_uses_refs().contains(used.id())
                && used.role() == SourceUseRole::Conversion
                && matches!(used.location(), SourceLocation::Subresource { namespace, field, .. }
                    if namespace == "textXmlAttribute" && field == "mass")
        }),
        "mass comes from this ship's vehicle XML attribute"
    );
    let [header, alpha, zulu] = values.failures.as_slice() else {
        return Err("expected one unreadable header and two unreadable bodies".into());
    };
    assert_eq!(values.failures, checked.failures(), "same sorted failures");
    assert!(header.record_path.is_empty(), "unreadable path sorts first");
    assert!(alpha.record_path.ends_with("ACME_Alpha"), "first body");
    assert!(zulu.record_path.ends_with("ACME_Zulu"), "last body");
    Ok(())
}
