// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_extraction::{
    Archive, CancelToken, EvidenceMode, EvidenceStatus, SourceEvidenceError, SourceValueState,
    SourcedValue,
};
use p4kx_testkit::{ArchiveBuilder, CryXmlByteOrder, CryXmlSignature, TestElement, TestEntry};
use serde::Serialize;

use super::{LooseDefinitionSnapshot, LooseDefinitionValues};
use crate::catalog_queries::equipment::markers;
use crate::catalog_queries::particle_libraries::{
    self, ParticleLibrary, ParticleLibraryElement, ParticleLibrarySelection,
};
use crate::catalog_queries::sdk_scope::{self, Activity};
use crate::catalog_queries::terrain::{LooseArchivePathState, TerrainGuidLinkState};
use crate::catalog_queries::{
    ArchiveValuesOnly, DatasetAvailability, LooseDefinitionSelection as Selection, soils, terrain,
};
use crate::catalog_read::original::{self, EntryCapture};
use crate::{CatalogError, ExportDiagnosticCode};

#[path = "archive_link_diagnostics_tests.rs"]
mod link_diagnostics;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const OWNER: &str = "dddddddd-0000-0000-0000-000000000001";
const TARGET: &str = "dddddddd-0000-0000-0000-000000000002";
const SOIL: &str = "Data/Libs/Planets/soil_sets/selected.soil";
const TEXTURES: &str = "Data/Libs/Planets/soil_sets/fixture.soiltextureset";
const MEDIA: &str = "Data/Textures/fixture/terrain.dds";

fn open(entries: impl IntoIterator<Item = TestEntry>) -> TestResult<(tempfile::TempDir, Archive)> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    entries
        .into_iter()
        .fold(ArchiveBuilder::v2(), ArchiveBuilder::entry)
        .write_to(&path)?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    Ok((folder, archive))
}

fn parity<Row: Serialize>(
    values: impl FnOnce() -> Result<LooseDefinitionValues<Row>, CatalogError>,
    checked: impl FnOnce() -> Result<LooseDefinitionSnapshot<Row>, CatalogError>,
) -> TestResult {
    let before = EntryCapture::optional_observation_count();
    let (result, reads) = sdk_scope::observe(values)?;
    assert_eq!(
        EntryCapture::optional_observation_count(),
        before,
        "no optional field observations"
    );
    assert!(
        matches!(result.evidence, EvidenceStatus::Unassessed),
        "explicit opt-in"
    );
    assert!(
        matches!(result.availability, DatasetAvailability::Available),
        "eligible owner"
    );
    assert!(result.failed_entries.is_empty(), "all owners readable");
    assert!(!result.rows.is_empty(), "selected original owners");
    let (control, checked_reads) = sdk_scope::observe(checked)?;
    assert_eq!(reads, checked_reads, "same physical reads in order");
    assert!(
        control.is_selection_complete(),
        "checked coverage remains available"
    );
    assert!(
        EntryCapture::optional_observation_count() > before,
        "checked evidence still collected"
    );
    markers::check(&control.rows, &result.rows)
}

fn soil() -> String {
    format!(
        r#"{{"GUID":"{OWNER}","soilTextureSetGUID":"{TARGET}","oceanSecondaryColourWeight":1.0000}}"#
    )
}

#[test]
fn soil_links_and_texture_paths_work_without_dataforge_or_media_reads() -> TestResult {
    let texture = format!(r#"{{"GUID":"{TARGET}","groundLayers":[{{"textureName":"{MEDIA}"}}]}}"#);
    let (_folder, archive) = open([
        TestEntry::stored(SOIL, soil()),
        TestEntry::stored(TEXTURES, texture).encrypted(),
        TestEntry::stored(MEDIA, "unreadable texture").with_crc32c(0),
    ])?;
    let view = ArchiveValuesOnly::new(&archive);
    let selection = Selection::ArchivePath(SOIL);
    parity(
        || view.read_soils(selection, None),
        || soils::read_soils(&archive, selection, None),
    )?;
    let target = Selection::Guid(TARGET.parse()?);
    parity(
        || view.read_soil_texture_sets(target, None),
        || soils::read_soil_texture_sets(&archive, target, None),
    )?;
    let owners = view.read_soils(selection, None)?;
    let [owner] = owners.rows.as_slice() else {
        return Err("one soil".into());
    };
    let link = owner.texture_set.as_ref().ok_or("texture set")?;
    assert_eq!(
        link.state.value(),
        Some(&TerrainGuidLinkState::Resolved),
        "GUID resolves"
    );
    assert_eq!(
        link.state.origin().evidence_mode(),
        EvidenceMode::ValuesOnly,
        "unassessed link"
    );
    assert_eq!(
        link.state.origin().contains_encrypted_source(),
        None,
        "no encryption assertion"
    );
    check_texture_reads(&view, target)
}

fn check_texture_reads(view: &ArchiveValuesOnly<'_>, target: Selection<'_>) -> TestResult {
    let (textures, reads) = sdk_scope::observe(|| view.read_soil_texture_sets(target, None))?;
    let [row] = textures.rows.as_slice() else {
        return Err("one texture set".into());
    };
    let entry = usize::try_from(row.identity.entry_index())?;
    assert_eq!(
        reads,
        [Activity::ReadEntry(entry)],
        "only the texture set is opened"
    );
    let ground = row.ground_textures.as_ref().ok_or("ground textures")?;
    let [slot] = ground.slots.as_slice() else {
        return Err("one texture".into());
    };
    assert_eq!(
        slot.target.state().value(),
        Some(&LooseArchivePathState::Resolved),
        "directory link"
    );
    Ok(())
}

#[test]
fn terrain_values_preserve_guid_slots_numbers_and_authored_fields() -> TestResult {
    let ecosystem = format!(
        r#"{{"GUID":"{OWNER}","name":"@fixture","Textures":{{"ecoSystemClimateTexture":"{MEDIA}"}}}}"#
    );
    let shading = format!(
        r#"{{"GUID":"{OWNER}","groundLayer":{{"textureName":"{MEDIA}","gloss":7}},"fRoughness":1.2500}}"#
    );
    let geology = format!(
        r#"{{"GUID":"{OWNER}","scatteredAssets":[null,"{TARGET}"],"geologyTextureSetGUID":"{TARGET}"}}"#
    );
    let layers = format!(
        r#"{{"GUID":"{TARGET}","biplanarLayers":[{{"textureName":"{MEDIA}"}}],"fMinRoughness":0.4500}}"#
    );
    let (_folder, archive) = open([
        TestEntry::stored("Data/Libs/EcoSystems/fixture.eco", ecosystem),
        TestEntry::stored(
            "Data/Libs/Planets/shading_classes/fixture.shadingclass",
            shading,
        ),
        TestEntry::stored("Data/Libs/Planets/geology_sets/fixture.geology", geology),
        TestEntry::stored(
            "Data/Libs/Planets/geology_sets/fixture.geotextureset",
            layers,
        )
        .encrypted(),
        TestEntry::stored(MEDIA, "unreadable texture").with_crc32c(0),
    ])?;
    let view = ArchiveValuesOnly::new(&archive);
    let owner = Selection::Guid(OWNER.parse()?);
    let all = Selection::All;
    parity(
        || view.read_ecosystems(owner, None),
        || terrain::read_ecosystems(&archive, owner, None),
    )?;
    parity(
        || view.read_shading_classes(owner, None),
        || terrain::read_shading_classes(&archive, owner, None),
    )?;
    parity(
        || view.read_geology_sets(all, None),
        || terrain::read_geology_sets(&archive, all, None),
    )?;
    parity(
        || view.read_geology_texture_sets(all, None),
        || terrain::read_geology_texture_sets(&archive, all, None),
    )
}

#[test]
fn particle_values_preserve_text_attributes_parent_nodes_and_rain_states() -> TestResult {
    let xml = r#"<ParticleLibrary><Particles><Params RainOcclusion="false" Texture="a">body</Params><Params/></Particles></ParticleLibrary>"#;
    let cry = TestElement::new("ParticleLibrary")
        .child(
            TestElement::new("Particles").child(
                TestElement::new("Params")
                    .attribute("RainOcclusion", "bad")
                    .content("text"),
            ),
        )
        .to_cryxml(CryXmlSignature::CryXmlB, CryXmlByteOrder::Little);
    let (_folder, archive) = open([
        TestEntry::stored("Data/Libs/Particles/text.xml", xml),
        TestEntry::stored("Data/Libs/Particles/binary.xml", cry).encrypted(),
        TestEntry::stored("Data/Libs/Particles/other.xml", "<Other/>"),
    ])?;
    let view = ArchiveValuesOnly::new(&archive);
    let all = ParticleLibrarySelection::All;
    parity(
        || view.read_particle_libraries(all, None),
        || particle_libraries::read_particle_libraries(&archive, all, None),
    )?;
    let libraries = view.read_particle_libraries(all, None)?;
    let states = libraries
        .rows
        .iter()
        .flat_map(ParticleLibrary::nodes)
        .filter_map(ParticleLibraryElement::rain_occlusion)
        .map(SourcedValue::state)
        .collect::<Vec<_>>();
    assert_eq!(
        states,
        [
            SourceValueState::Present,
            SourceValueState::Absent,
            SourceValueState::Invalid
        ],
        "typed attributes retain original order"
    );
    Ok(())
}

#[test]
fn duplicate_owners_retain_failed_candidates_and_exact_retries() -> TestResult {
    let (_folder, archive) = open([
        TestEntry::stored(SOIL, soil()),
        TestEntry::stored("Data/Libs/Planets/soil_sets/alias.soil", soil()),
        TestEntry::stored("Data/Libs/Planets/soil_sets/broken.soil", "{"),
        TestEntry::stored("Data/Libs/Planets/soil_sets/damaged.soil", "{}").with_crc32c(0),
        TestEntry::stored(TEXTURES, "{"),
    ])?;
    let view = ArchiveValuesOnly::new(&archive);
    let selection = Selection::Guid(OWNER.parse()?);
    let results = view.read_soils(selection, None)?;
    let checked = soils::read_soils(&archive, selection, None)?;
    markers::check(&checked.rows, &results.rows)?;
    let [first, last] = results.rows.as_slice() else {
        return Err("two physical aliases".into());
    };
    assert!(
        first.identity.entry_index() < last.identity.entry_index(),
        "directory order"
    );
    let link = first.texture_set.as_ref().ok_or("original selector")?;
    assert_eq!(
        link.state.value(),
        Some(&TerrainGuidLinkState::Unavailable),
        "unreadable target"
    );
    let [malformed, damaged] = results.failed_entries.as_slice() else {
        return Err("two failed GUID candidates".into());
    };
    assert_eq!(
        malformed.code,
        ExportDiagnosticCode::MalformedSource,
        "broken JSON"
    );
    assert_eq!(
        damaged.code,
        ExportDiagnosticCode::SourceReadFailure,
        "checksum failure"
    );
    let exact = view.read_soils(Selection::EntryIndex(damaged.entry_index), None)?;
    assert_eq!(
        exact.failed_entries.as_slice(),
        std::slice::from_ref(damaged),
        "same failure"
    );
    Ok(())
}

#[test]
fn malformed_xml_and_empty_selection_remain_distinct_from_cancellation() -> TestResult {
    let (_folder, archive) = open([TestEntry::stored(
        "Data/Libs/Particles/broken.xml",
        "<ParticleLibrary>",
    )])?;
    let view = ArchiveValuesOnly::new(&archive);
    let failed = view.read_particle_libraries(ParticleLibrarySelection::All, None)?;
    let [broken] = failed.failed_entries.as_slice() else {
        return Err("one XML failure".into());
    };
    assert_eq!(
        broken.code,
        ExportDiagnosticCode::MalformedSource,
        "broken XML"
    );
    assert!(
        matches!(failed.availability, DatasetAvailability::Unavailable),
        "no readable XML"
    );
    let empty = view.read_geology_sets(Selection::All, None)?;
    assert!(
        matches!(empty.evidence, EvidenceStatus::Unassessed),
        "empty result is unassessed"
    );
    let token = CancelToken::new();
    token.cancel();
    assert!(
        matches!(
            view.read_geology_sets(Selection::All, Some(&token)),
            Err(CatalogError::Cancelled)
        ),
        "cancelled empty scope"
    );
    Ok(())
}

#[test]
fn nested_and_parallel_calls_isolate_their_archive_captures() -> TestResult {
    let (_folder, archive) = open([TestEntry::stored(SOIL, soil()).encrypted()])?;
    let checked = || soils::read_soils(&archive, Selection::All, None);
    let view = ArchiveValuesOnly::new(&archive);
    let (nested, concurrent) = std::thread::scope(|scope| {
        let worker = scope.spawn(checked);
        let nested = original::with_entry_values(&archive, |outer| {
            assert!(
                checked()?.is_selection_complete(),
                "checked inside values scope"
            );
            original::with_entry_values(&archive, |inner| {
                assert!(
                    !outer.source_uses().is_same_inventory(inner.source_uses()),
                    "separate inventories"
                );
                assert!(
                    matches!(
                        inner.source_uses().freeze(),
                        Err(SourceEvidenceError::UnassessedInventory)
                    ),
                    "no source receipt"
                );
                view.read_soils(Selection::All, None)
            })
        });
        (nested, worker.join())
    });
    let control = concurrent.map_err(|_| "checked query worker failed")??;
    let [row] = control.rows.as_slice() else {
        return Err("one encrypted soil".into());
    };
    assert_eq!(
        row.guid.origin().contains_encrypted_source(),
        Some(true),
        "concurrent checked query retains the encrypted owner"
    );
    markers::check(&control.rows, &nested?.rows)
}
