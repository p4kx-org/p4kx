// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::starmap::{
    NavigationData, NavigationTargets, read_navigation_targets, read_navigation_targets_from,
};
use p4kx_extraction::{DataForgeEntry, Guid};

use super::{CatalogLanguageSelection, CatalogQuerySession, TestResult, open_readable_fixture};

#[test]
fn duplicate_guids_preserve_physical_candidates_and_cancellation() -> TestResult {
    use super::fixture;
    use p4kx_export::CatalogError;
    use p4kx_extraction::{Archive, CancelToken};
    use p4kx_testkit::{ArchiveBuilder, TestEntry, TestRecord, TestStruct};

    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    let data = fixture::database()
        .structure(TestStruct::new("Unrelated"))
        .record(TestRecord::new(
            fixture::SECOND,
            "Unrelated",
            "Unrelated.Alias",
            "other/alias.xml",
        ))
        .build();
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", data))
        .write_to(&path)?;
    let archive = Archive::open(&path)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let id = forge
        .records()
        .find(|row| {
            row.record_path()
                .is_ok_and(|path| path == "selected/preset/second")
        })
        .ok_or("second preset")?
        .guid();
    let targets = read_navigation_targets_from(&archive, &entry, &[id, id], None)?;
    let [first, second] = targets.candidates(id).ok_or("duplicate GUID")? else {
        return Err("expected two physical records".into());
    };
    assert!(first.record_index < second.record_index);
    assert!(matches!(first.data, NavigationData::Preset(_)));
    assert!(matches!(second.data, NavigationData::Other));
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(matches!(
        read_navigation_targets_from(&archive, &entry, &[id], Some(&cancel)),
        Err(CatalogError::Cancelled)
    ));
    Ok(())
}

#[test]
fn navigation_targets_preserve_preset_object_type_and_missing_identities() -> TestResult {
    let (_directory, archive) = open_readable_fixture()?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let guid = |path: &str| {
        forge
            .records()
            .find(|record| record.record_path().is_ok_and(|value| value == path))
            .map(|record| record.guid())
            .ok_or("missing fixture record")
    };
    let preset = guid("selected/preset/first")?;
    let object = guid("libs/foundry/records/starmap/pu/fixture")?;
    let absent = Guid::from_stored([0xfe; 16]);
    let excluded = guid("libs/foundry/records/starmap/arena/fixture")?;
    let ids = [preset, object, preset, absent, excluded];
    let session = CatalogQuerySession::from_entry(
        &archive,
        &entry,
        CatalogLanguageSelection::AllAvailable,
        None,
    )?;
    for targets in [
        read_navigation_targets(&archive, &ids, None)?,
        read_navigation_targets_from(&archive, &entry, &ids, None)?,
        session.parsed(None)?.read_navigation_targets(&ids, None)?,
    ] {
        assert_preset(&targets, preset)?;
        let [row] = targets.candidates(object).ok_or("object")? else {
            return Err("expected one object".into());
        };
        assert!(matches!(row.data, NavigationData::Object(_)));
        let [outside] = targets.candidates(excluded).ok_or("excluded")? else {
            return Err("expected one physical non-PU object".into());
        };
        assert!(matches!(outside.data, NavigationData::Excluded));
        assert!(matches!(targets.candidates(absent), Some([])));
        assert!(targets.candidates(Guid::default()).is_none());
    }
    Ok(())
}

fn assert_preset(targets: &NavigationTargets, preset: Guid) -> TestResult {
    let [row] = targets.candidates(preset).ok_or("preset")? else {
        return Err("expected one physical preset".into());
    };
    let NavigationData::Preset(settings) = &row.data else {
        return Err("expected preset".into());
    };
    let visibility = settings.visibility.as_ref().ok_or("visibility")?;
    assert_eq!(
        visibility.block_travel.value(),
        Some(&true),
        "the preset blocks travel"
    );
    assert_eq!(
        visibility.block_travel.origin().contains_encrypted_source(),
        Some(true),
        "the preset retains the encrypted input marker"
    );
    let id = settings
        .object_type
        .value()
        .ok_or("type link")?
        .guid()
        .into_value()
        .ok_or("type GUID")?;
    let [ty] = targets.candidates(id).ok_or("type")? else {
        return Err("expected one type".into());
    };
    let NavigationData::Type(ty) = &ty.data else {
        return Err("expected type".into());
    };
    assert_eq!(
        ty.valid_quantum_travel_destination.value(),
        Some(&false),
        "the referenced type has its own destination rule"
    );
    Ok(())
}
