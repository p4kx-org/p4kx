// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::convert::Infallible;
use std::error::Error;

use p4kx_extraction::{Archive, CancelToken, EvidenceStatus, SourceEncryption, TextureMemberKeys};
use p4kx_testkit::{
    self, ArchiveBuilder, DataForgeBuilder, TestContainer, TestEntry, TestRecord, TestStruct,
};

use crate::CatalogError;
use crate::catalog_queries::loot::{self, HarvestPlacementLink};
use crate::catalog_queries::particle_libraries::{self, ParticleLibrarySelection};
use crate::catalog_queries::{ArchiveValuesOnly, AssetReadError, terrain};

#[path = "harvest_placement_marker_tests.rs"]
mod harvest_markers;
#[path = "harvest_placement_values_tests.rs"]
mod harvest_values;
#[path = "material_surface_read_tests.rs"]
mod material_surfaces;

type TestResult = Result<(), Box<dyn Error>>;

fn archive(builder: &ArchiveBuilder) -> Result<(tempfile::TempDir, Archive), Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    builder.write_to(&path)?;
    Ok((
        folder,
        Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?,
    ))
}

#[test]
fn material_slots_keep_original_positions_and_distinct_empty_values() -> TestResult {
    let xml = r#"<Material><Ignored/><SubMaterials><Other/><Material Name="proxy" SurfaceType=""/><Material Name="visible" SurfaceType="dense"/></SubMaterials></Material>"#;
    let (_folder, archive) =
        archive(&ArchiveBuilder::new().entry(TestEntry::stored("surface.MTL", xml).encrypted()))?;
    let result = terrain::read_material_surfaces(&archive, 0, None)?;
    assert_eq!(
        result.encryption,
        SourceEncryption::Encrypted,
        "document marker"
    );
    let view = ArchiveValuesOnly::new(&archive);
    let values = view.read_material_surfaces(0, None)?;
    assert_eq!(values.materials, result.materials, "ordered declarations");
    assert_eq!(values.entry_index, result.entry_index, "physical index");
    assert!(
        matches!(values.evidence, EvidenceStatus::Unassessed),
        "material evidence"
    );
    assert!(
        matches!(
            view.read_material_surfaces(1, None),
            Err(AssetReadError::Entry(1))
        ),
        "invalid material Entry"
    );
    let [root, proxy, visible] = result.materials.as_slice() else {
        return Err("expected three declarations".into());
    };
    assert_eq!(root.slot, None, "root has no slot");
    assert!(root.surface_types.is_empty(), "absent attribute");
    assert_eq!(proxy.slot, Some((1, 1)), "unknown siblings count");
    assert_eq!(proxy.names, ["proxy"], "proxy retained");
    assert_eq!(proxy.surface_types, [""], "explicit empty value");
    assert_eq!(visible.surface_types, ["dense"], "visible slot");
    assert!(
        matches!(
            terrain::read_material_surfaces(&archive, 1, None),
            Err(AssetReadError::Entry(1))
        ),
        "out-of-range selection"
    );
    Ok(())
}

#[test]
fn particle_selectors_preserve_duplicate_headers_parts_and_unresolved_paths() -> TestResult {
    let xml = r#"<ParticleLibrary><Particles Texture="ignored"><Params Texture="Textures/drop.tif" NormalTexture=""/><Params Texture="Data/Textures/missing.dds"/></Particles></ParticleLibrary>"#;
    let (_folder, archive) = archive(
        &ArchiveBuilder::new()
            .entry(TestEntry::stored("Data/Libs/Particles/rain.xml", xml))
            .entry(TestEntry::stored("Data/Textures/drop.dds", "a"))
            .entry(TestEntry::stored("Data/Textures/DROP.DDS", "b"))
            .entry(TestEntry::stored("Data/Textures/drop.dds.1", "part")),
    )?;
    let keys = TextureMemberKeys::try_new_with(&archive, |_| Ok::<_, Infallible>(()))?;
    let index = keys.index(&archive);
    let result =
        particle_libraries::read_particle_libraries(&archive, ParticleLibrarySelection::All, None)?;
    let [library] = result.rows.as_slice() else {
        return Err("one library".into());
    };
    let refs = library.texture_references().collect::<Vec<_>>();
    let [drop_ref, empty, missing] = refs.as_slice() else {
        return Err("three direct Params attributes".into());
    };
    let check = |_| Ok::<_, Infallible>(());
    assert_eq!(
        drop_ref
            .candidates_with(&index, check)?
            .ok_or("valid selector")?
            .len(),
        3,
        "both headers and the part"
    );
    assert!(
        empty.candidates_with(&index, check)?.is_none(),
        "empty selector"
    );
    assert!(
        missing
            .candidates_with(&index, check)?
            .ok_or("valid path")?
            .is_empty(),
        "valid path without matches"
    );
    Ok(())
}

const TYPE: &str = "SubHarvestableMultiConfigRecord";
const CONFIG: &str = "00000000-0000-0000-0000-000000000001";
const OWNER: &str = "00000000-0000-0000-0000-000000000002";
const TARGET: &str = "Data/ObjectContainers/child.socpak";

fn database(kind: &str) -> DataForgeBuilder {
    DataForgeBuilder::new()
        .version(8)
        .structure(TestStruct::new(kind))
        .record(TestRecord::new(
            1,
            kind,
            "fixture",
            "libs/foundry/records/fixture.xml",
        ))
}

fn container() -> TestContainer {
    let xml = format!(
        r#"<ObjectContainer><ChildObjectContainers><Child external="1" guid="{OWNER}" name="{TARGET}" pos="0,0,0" rot="1,0,0,0"><InstanceMetadata><HarvestableComponent/></InstanceMetadata></Child><Child class="HarvestableStreamableObjectContainer" guid="00000000-0000-0000-0000-000000000003"/></ChildObjectContainers></ObjectContainer>"#
    );
    TestContainer::new().entry(TestEntry::stored("cave.xml", xml))
}

fn entity(path: &str, config: &str) -> String {
    format!(
        r#"<Entity EntityCryGUID="{{{OWNER}}}" Pos="3,4,5"><PropertiesDataCore><EntityComponentObjectContainer objectContainer="{path}"/><HarvestableComponent><looseSubConfigBase multiConfigRef="{config}"/></HarvestableComponent></PropertiesDataCore></Entity>"#
    )
}

fn fixture(container: &TestContainer, database: &DataForgeBuilder) -> ArchiveBuilder {
    ArchiveBuilder::new()
        .entry(TestEntry::stored(
            "Data/ObjectContainers/cave.socpak",
            container.build(),
        ))
        .entry(TestEntry::stored(TARGET, b"unopened"))
        .entry(TestEntry::stored("Data/Game2.dcb", database.build()))
        .entry(TestEntry::stored(
            "entdata/unrelated.entxml",
            entity(TARGET, CONFIG),
        ))
}

#[test]
fn harvest_join_uses_physical_owner_and_target_without_a_location_type() -> TestResult {
    const UTF8_NAMES: u16 = 1 << 11;
    for (flags, encryption) in [
        (0, SourceEncryption::Unencrypted),
        (UTF8_NAMES, SourceEncryption::Unknown),
    ] {
        check_harvest_origin(flags, encryption)?;
    }
    Ok(())
}

fn check_harvest_origin(flags: u16, encryption: SourceEncryption) -> TestResult {
    let container = container().with_local_flags(flags).entry(TestEntry::stored(
        "cave/entdata/a.entxml",
        entity(r"OBJECTCONTAINERS\Child.socpak", CONFIG),
    ));
    let container = container.entry(TestEntry::stored(
        "notentdata/unrelated.entxml",
        entity(TARGET, CONFIG),
    ));
    let (_folder, archive) = archive(&fixture(&container, &database(TYPE)))?;
    let result = loot::read_harvest_placements(&archive, 0, None)?;
    let [resolved, missing] = result.placements.as_slice() else {
        return Err("two placements".into());
    };
    assert_eq!(
        resolved.link,
        HarvestPlacementLink::Resolved { record_index: 0 },
        "unique typed Record"
    );
    assert_eq!(resolved.entity_indices, [1], "same-container owner only");
    assert_eq!(
        resolved.entity_indices_encryption, encryption,
        "the entity selection uses the nested member"
    );
    assert_eq!(
        resolved.link_encryption, encryption,
        "the link retains the entity evidence"
    );
    let candidate = result.entities.get(&1).ok_or("entity")?;
    let [config] = candidate.configs.as_slice() else {
        return Err("expected one config".into());
    };
    assert_eq!(
        config.records_encryption, encryption,
        "the selector carries the same entity evidence"
    );
    assert_eq!(resolved.positions, ["0,0,0"], "descriptor frame");
    assert_eq!(candidate.positions, ["3,4,5"], "entity frame");
    assert_eq!(
        missing.link,
        HarvestPlacementLink::MissingEntity,
        "missing owner document"
    );
    Ok(())
}

#[test]
fn duplicate_owners_and_containers_never_pick_a_first_match() -> TestResult {
    let first = container().entry(TestEntry::stored(
        "entdata/a.entxml",
        entity(TARGET, CONFIG),
    ));
    let second = first.entry(TestEntry::stored(
        "entdata/b.entxml",
        entity(TARGET, CONFIG),
    ));
    let (_folder, input) = archive(&fixture(&second, &database(TYPE)))?;
    let result = loot::read_harvest_placements(&input, 0, None)?;
    let placement = result.placements.first().ok_or("placement")?;
    assert_eq!(
        placement.entity_indices,
        [1, 2],
        "all matching physical owners"
    );
    assert_eq!(
        placement.link,
        HarvestPlacementLink::AmbiguousOwner,
        "ambiguous owner"
    );
    let one = container().entry(TestEntry::stored(
        "entdata/a.entxml",
        entity(TARGET, CONFIG),
    ));
    let (_other, duplicate) = archive(
        &fixture(&one, &database(TYPE)).entry(TestEntry::stored(TARGET.to_uppercase(), b"second")),
    )?;
    let result = loot::read_harvest_placements(&duplicate, 0, None)?;
    assert_eq!(
        result.placements.first().ok_or("placement")?.link,
        HarvestPlacementLink::AmbiguousContainer,
        "duplicate container candidates"
    );
    Ok(())
}

#[test]
fn missing_invalid_and_wrong_type_references_are_distinct() -> TestResult {
    use HarvestPlacementLink as Link;
    for (path, config, expected) in [
        (TARGET, CONFIG, Link::WrongRecordType),
        (TARGET, OWNER, Link::MissingRecord),
        (TARGET, "bad", Link::InvalidConfig),
        ("absent.socpak", CONFIG, Link::MissingContainer),
        ("child", CONFIG, Link::MissingContainer),
        (
            "ObjectContainers/cave.socpak",
            CONFIG,
            Link::DifferentContainer,
        ),
    ] {
        let one = container().entry(TestEntry::stored("entdata/a.entxml", entity(path, config)));
        let (_folder, input) = archive(&fixture(&one, &database("Other")))?;
        let result = loot::read_harvest_placements(&input, 0, None)?;
        assert_eq!(
            result.placements.first().ok_or("placement")?.link,
            expected,
            "first unresolved join step"
        );
    }
    Ok(())
}

#[test]
fn repeated_configuration_records_remain_distinct() -> TestResult {
    let one = container().entry(TestEntry::stored(
        "entdata/a.entxml",
        entity(TARGET, CONFIG),
    ));
    let duplicate = database(TYPE).record(TestRecord::new(
        1,
        TYPE,
        "second",
        "libs/foundry/records/second.xml",
    ));
    let (_folder, input) = archive(&fixture(&one, &duplicate))?;
    let result = loot::read_harvest_placements(&input, 0, None)?;
    assert_eq!(
        result.placements.first().ok_or("placement")?.link,
        HarvestPlacementLink::AmbiguousConfig,
        "duplicate Record GUID"
    );
    let records = &result
        .entities
        .get(&1)
        .ok_or("owner")?
        .configs
        .first()
        .ok_or("selector")?
        .records;
    assert_eq!(
        records
            .iter()
            .map(|record| record.record_index)
            .collect::<Vec<_>>(),
        [0, 1],
        "all physical Records"
    );
    Ok(())
}

#[test]
fn ambiguous_descriptors_invalid_entities_and_cancellation_fail_closed() -> TestResult {
    let twice = container().entry(TestEntry::stored("other/CAVE.XML", "<ObjectContainer/>"));
    let (_folder, input) = archive(&fixture(&twice, &database(TYPE)))?;
    assert!(
        matches!(loot::read_harvest_placements(&input,0,None),Err(AssetReadError::DescriptorSelection(rows)) if rows==[0,1]),
        "all descriptor candidates"
    );
    let broken = container().entry(TestEntry::stored("entdata/broken.entxml", "<Entity>"));
    let (_other, malformed) = archive(&fixture(&broken, &database(TYPE)))?;
    assert!(
        matches!(
            loot::read_harvest_placements(&malformed, 0, None),
            Err(AssetReadError::Xml { .. })
        ),
        "malformed XML does not become a missing owner"
    );
    let cancel = CancelToken::default();
    cancel.cancel();
    assert!(
        matches!(
            loot::read_harvest_placements(&malformed, 0, Some(&cancel)),
            Err(AssetReadError::Catalog(CatalogError::Cancelled))
        ),
        "cancelled before parsing"
    );
    Ok(())
}
