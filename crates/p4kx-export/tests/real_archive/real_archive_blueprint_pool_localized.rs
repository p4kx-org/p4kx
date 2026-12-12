// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;

use p4kx_export::catalog_queries::crafting::BlueprintPoolSnapshot;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability,
    TextForms,
};
use p4kx_export::{Kind, is_kind_leftover};
use p4kx_extraction::{
    Archive, DataForge, DataForgeEntry, Guid, Language, LocalizationSet, Record, SourceValueState,
    Value, display_text, is_placeholder_key,
};

use crate::real_archive_catalog_table_parity::{TestResult, require_marker_inventory};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification;

const ENGLISH: Language = Language::English;

struct OriginalPool {
    owner_indices: Vec<u32>,
    skipped_leftovers: usize,
    index: u32,
    guid: Guid,
    name_key: String,
    use_first_element: OriginalFlag,
    english_source: String,
}

struct PoolCensus<'source> {
    owner_indices: Vec<u32>,
    skipped_leftovers: usize,
    nominated: Record<'source>,
}

struct OriginalFlag {
    state: SourceValueState,
    value: Option<bool>,
}

#[test]
#[ignore = "real Archive: requires the installed Archive, key, Build and Blueprint pool GUID"]
fn installed_blueprint_pool_localized_names_match_original_records() -> TestResult {
    let guid: Guid = env::var("P4KX_BLUEPRINT_POOL_WITNESS_GUID")
        .map_err(|_| "Configure the private Blueprint pool witness GUID")?
        .parse()?;
    if guid == Guid::default() {
        return Err("The Blueprint pool witness GUID must be nonzero".into());
    }
    equipment_input::with_archive(|archive| {
        let build = archive.build().ok_or("Archive build required")?;
        let entry = DataForgeEntry::read(archive)?;
        let original = read_original(archive, &entry, guid)?;
        let session = CatalogQuerySession::from_entry(
            archive,
            &entry,
            CatalogLanguageSelection::AllAvailable,
            None,
        )?;
        session.with_localized_blueprint_pools(CatalogRecordSelection::All, None, |snapshot| {
            assert!(
                snapshot.build() == Some(build),
                "The Blueprint pool snapshot must match the installed Archive build"
            );
            compare(&snapshot, &original)?;
            real_archive_verification::print_line(&format!(
                "Blueprint pool localized SDK: build={} records={} skippedLeftovers={} keys={}",
                build.change_number(),
                snapshot.rows().len(),
                original.skipped_leftovers,
                snapshot.game_texts().len(),
            ));
            Ok(())
        })?
    })
}

fn read_original(
    archive: &Archive,
    entry: &DataForgeEntry,
    guid: Guid,
) -> TestResult<OriginalPool> {
    let (owner_indices, skipped_leftovers, index, name_key, use_first_element) = {
        let forge = entry.open()?;
        let census = census_pools(&forge, guid)?;
        let owner = census.nominated;
        let tree = owner.tree()?;
        let Some(Value::Locale(key)) = tree.root().field("blueprintPoolDisplayName") else {
            return Err("The nominated Blueprint pool has no authored Locale name".into());
        };
        if key.is_empty() || is_placeholder_key(key) {
            return Err("The nominated Blueprint pool needs a non-placeholder name key".into());
        }
        let use_first_element = read_flag(tree.root().field("useFirstElementAsDisplayName"))?;
        (
            census.owner_indices,
            census.skipped_leftovers,
            owner.index(),
            (*key).to_owned(),
            use_first_element,
        )
    };
    let localizations = LocalizationSet::read(archive, &[ENGLISH])?;
    let texts = localizations.index()?;
    let english_source = texts
        .text(&name_key, ENGLISH)
        .filter(|text| !text.is_empty())
        .ok_or("The nominated Blueprint pool has no nonempty English name")?
        .to_owned();
    Ok(OriginalPool {
        owner_indices,
        skipped_leftovers,
        index,
        guid,
        name_key,
        use_first_element,
        english_source,
    })
}

fn census_pools<'source>(
    forge: &'source DataForge<'_>,
    guid: Guid,
) -> TestResult<PoolCensus<'source>> {
    let kind = Kind::BlueprintPools;
    let rule = kind.rule().ok_or("Blueprint pool Record admission rule")?;
    let mut nominated = None;
    let mut owner_indices = Vec::new();
    let mut skipped_leftovers = 0;
    for record in forge.records() {
        let source_type = record.type_name()?;
        if source_type != rule.type_name {
            continue;
        }
        let path = record.record_path()?;
        if !rule.matches_path(path) {
            continue;
        }
        if is_kind_leftover(kind, path, record.name()?) {
            skipped_leftovers += 1;
            continue;
        }
        owner_indices.push(record.index());
        if record.guid() == guid && nominated.replace(record).is_some() {
            return Err("The nominated Blueprint pool GUID occurs more than once".into());
        }
    }
    let nominated = nominated
        .ok_or("The nominated Blueprint pool is absent from the selected physical owners")?;
    Ok(PoolCensus {
        owner_indices,
        skipped_leftovers,
        nominated,
    })
}

fn read_flag(value: Option<&Value<'_>>) -> TestResult<OriginalFlag> {
    let (state, value) = match value {
        None => (SourceValueState::Absent, None),
        Some(Value::Null) => (SourceValueState::Null, None),
        Some(Value::Bool(value)) => (SourceValueState::Present, Some(*value)),
        Some(_) => return Err("The authored first-element name switch is not a boolean".into()),
    };
    Ok(OriginalFlag { state, value })
}

fn compare(snapshot: &BlueprintPoolSnapshot<'_>, original: &OriginalPool) -> TestResult {
    require_marker_inventory(snapshot.source_inventory())?;
    compare_coverage_and_owners(snapshot, original)?;
    compare_nominated_pool(snapshot, original)
}

fn compare_coverage_and_owners(
    snapshot: &BlueprintPoolSnapshot<'_>,
    original: &OriginalPool,
) -> TestResult {
    assert!(
        matches!(snapshot.availability(), DatasetAvailability::Available),
        "The Blueprint pool dataset must be available"
    );
    let coverage = snapshot.coverage();
    let incomplete_counts = (
        coverage.unreadable_headers.len(),
        coverage.unreadable_bodies.len(),
        coverage.incomplete_fields.len(),
    );
    assert_eq!(
        incomplete_counts,
        (0, 0, 0),
        "Blueprint pool coverage must have no unreadable headers or bodies and no incomplete fields"
    );
    assert_eq!(
        coverage.skipped_leftovers, original.skipped_leftovers,
        "Blueprint pool skipped-leftover count must match the DataForge census"
    );
    let mut indices = snapshot
        .rows()
        .iter()
        .map(|pool| {
            pool.source()
                .record_index()
                .value()
                .copied()
                .ok_or("Pool physical index")
        })
        .collect::<Result<Vec<_>, _>>()?;
    indices.sort_unstable();
    assert!(
        indices == original.owner_indices,
        "Blueprint pool physical owner indices must match the DataForge census"
    );
    Ok(())
}

fn compare_nominated_pool(
    snapshot: &BlueprintPoolSnapshot<'_>,
    original: &OriginalPool,
) -> TestResult {
    let pool = snapshot
        .rows()
        .iter()
        .find(|pool| pool.source().record_index().value() == Some(&original.index))
        .ok_or("Missing nominated Blueprint pool")?;
    assert!(
        pool.source().record_index().value() == Some(&original.index),
        "The nominated Blueprint pool must retain its physical record index"
    );
    assert!(
        pool.source().guid().value().copied() == Some(original.guid),
        "The nominated Blueprint pool must retain its physical GUID"
    );
    let use_first = pool.use_first_element_as_display_name();
    assert_eq!(
        use_first.state(),
        original.use_first_element.state,
        "The first-element name switch must retain its authored state"
    );
    assert_eq!(
        use_first.value(),
        original.use_first_element.value.as_ref(),
        "The first-element name switch must retain its authored value"
    );
    let name = pool.blueprint_pool_display_name();
    let reference = name
        .value()
        .ok_or("Missing protected Blueprint pool reference")?;
    let text = snapshot
        .game_text(reference)
        .ok_or("Missing Blueprint pool text row")?;
    assert!(
        text.key().value().copied() == Some(original.name_key.as_str()),
        "The protected Blueprint pool name must resolve to its authored key"
    );
    let forms = text
        .translations()
        .value()
        .ok_or("Missing translation table")?;
    let english = forms
        .get(ENGLISH.code())
        .ok_or("Missing English translation state")?;
    compare_english_name(english, &original.english_source);
    Ok(())
}

fn compare_english_name(english: &TextForms<'_>, source: &str) {
    assert_eq!(
        english.source_text.state(),
        SourceValueState::Present,
        "The English Blueprint pool source text must be present"
    );
    assert!(
        english.source_text.value().map(AsRef::as_ref) == Some(source),
        "The English Blueprint pool source text must match the archive translation"
    );
    assert_eq!(
        english.display_text.state(),
        SourceValueState::Present,
        "The English Blueprint pool display text must be present"
    );
    let display = display_text(source);
    assert!(
        english.display_text.value().map(AsRef::as_ref) == Some(display.as_ref()),
        "The English Blueprint pool display text must match the formatted source translation"
    );
}
