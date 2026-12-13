// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::catalog_queries::equipment::{
    self, ItemDefinitionComponentKind, ItemDefinitionSnapshot,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogRecordSelection, PublicNameRef,
};
use p4kx_extraction::{
    Archive, ArchiveWatch, Build, DataForge, DataForgeEntry, Guid, Language, LocalizationEntry,
    Record, StructValue, Value,
};
use p4kx_testkit::{real_archive_key, real_archive_path};

use crate::real_archive_text_oracle::Oracle;
use crate::real_archive_verification;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const LIVE_CHANGE: &str = "13220821";
const PEPPERBOX_INDEX: u32 = 83_760;
const PEPPERBOX_NAME: &str = "EntityClassDefinition.Turret_PDC_BEHR_M";
const PEPPERBOX_GUID: &str = "128ad66c-09a2-43e3-9080-18a018490e96";
const PEPPERBOX_PATH: &str = "libs/foundry/records/entities/scitem/ships/turret/turret_pdc_behr_m";
const SHORT_KEY: &str = "@item_NameBEHR_PDC_MissileLauncher_short";
const LANGUAGE: Language = Language::English;

struct OriginalNames<'source> {
    record: Record<'source>,
    component: u32,
    full_key: &'source str,
    short_key: &'source str,
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K to LIVE 13220821 and pass --ignored"]
fn installed_pepperbox_item_definitions_keep_both_original_names() -> TestResult {
    let path = real_archive_path().map_err(|_| "configured LIVE Archive path")?;
    let key = real_archive_key().map_err(|_| "configured Archive key")?;
    let archive = Archive::open_with_key(path, Some(key))?;
    let build = archive.build().ok_or("the LIVE Build manifest")?;
    assert_eq!(
        build.change_number(),
        LIVE_CHANGE,
        "this witness uses the nominated LIVE Build"
    );
    let watch = ArchiveWatch::new(&archive);
    watch.check()?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let original = original_names(&forge)?;
    let locale = LocalizationEntry::read(&archive, LANGUAGE)?;
    let oracle = Oracle::parse(locale.text().text());
    equipment::with_item_definitions_from(
        &archive,
        &entry,
        CatalogRecordSelection::RecordIndex(original.record.index()),
        CatalogLanguageSelection::Selected(&[LANGUAGE]),
        None,
        |snapshot| verify_snapshot(&snapshot, build, &original, &oracle),
    )??;
    watch.check()?;
    real_archive_verification::print_line(
        "item names: one physical LIVE item, two original Locale keys, two English source and display forms matched",
    );
    Ok(())
}

fn original_names<'source>(
    forge: &'source DataForge<'source>,
) -> TestResult<OriginalNames<'source>> {
    let record = forge
        .record(PEPPERBOX_INDEX)
        .ok_or("the original Pepperbox Entity Record")?;
    let guid: Guid = PEPPERBOX_GUID.parse()?;
    assert_eq!(
        record.guid(),
        guid,
        "the nominated Record has the original Pepperbox GUID"
    );
    assert_eq!(
        record.name()?,
        PEPPERBOX_NAME,
        "the same physical Record has the original Entity name"
    );
    assert!(
        record.record_path()?.eq_ignore_ascii_case(PEPPERBOX_PATH),
        "the same physical Record has the original authored path"
    );
    let tree = record.tree()?;
    let Some(Value::Array(components)) = tree.field("Components") else {
        return Err("the original Components array".into());
    };
    let mut attachments = components.iter().enumerate().filter_map(|(index, value)| {
        let Value::Struct(component) = value else {
            return None;
        };
        (component.type_name() == "SAttachableComponentParams").then_some((index, component))
    });
    let (component, attachment) = attachments
        .next()
        .ok_or("the original attachment component")?;
    if attachments.next().is_some() {
        return Err("the Pepperbox attachment selection is ambiguous".into());
    }
    let definition = original_struct(attachment, "AttachDef")?;
    let locale = original_struct(definition, "Localization")?;
    let (Some(Value::Locale(full_key)), Some(Value::Locale(short_key))) =
        (locale.field("Name"), locale.field("ShortName"))
    else {
        return Err("both independent original fields must use Locale storage".into());
    };
    assert!(!full_key.is_empty(), "the original full key is populated");
    assert_eq!(
        *short_key, SHORT_KEY,
        "the observed ShortName key belongs to Pepperbox"
    );
    assert_ne!(full_key, short_key, "the two original keys are independent");
    Ok(OriginalNames {
        record,
        component: u32::try_from(component)?,
        full_key,
        short_key,
    })
}

fn original_struct<'record, 'source>(
    parent: &'record StructValue<'source>,
    field: &str,
) -> TestResult<&'record StructValue<'source>> {
    match parent.field(field) {
        Some(Value::Struct(value)) => Ok(value),
        _ => Err(format!("the original attachment has no readable {field} Struct").into()),
    }
}

fn verify_snapshot(
    snapshot: &ItemDefinitionSnapshot<'_>,
    build: &Build,
    original: &OriginalNames<'_>,
    oracle: &Oracle,
) -> TestResult {
    assert_eq!(
        snapshot.build(),
        Some(build),
        "the SDK retains the installed Build"
    );
    let [row] = snapshot.rows() else {
        return Err("the exact physical Record query must return one row".into());
    };
    assert_eq!(
        row.source().record_index().value(),
        Some(&original.record.index()),
        "the SDK row has the original physical index"
    );
    assert_eq!(
        row.source().guid().value(),
        Some(&original.record.guid()),
        "the SDK row has the original Record GUID"
    );
    let components = row.components().value().ok_or("the SDK components")?;
    let component = components
        .iter()
        .find(|component| component.component_ordinal().value() == Some(&original.component))
        .ok_or("the SDK retains the original attachment ordinal")?;
    let ItemDefinitionComponentKind::Attachment(attachment) = component.body() else {
        return Err("the original component must remain an SDK attachment".into());
    };
    let localization = attachment
        .value()
        .and_then(|attachment| attachment.localization().value())
        .ok_or("the SDK attachment localization")?;
    let full = localization
        .name()
        .value()
        .ok_or("the SDK full name reference")?;
    let short = localization
        .short_name()
        .value()
        .ok_or("the SDK short name reference")?;
    assert_ne!(
        full.as_str(),
        short.as_str(),
        "the two names remain distinct references"
    );
    verify_name(snapshot, full, original.full_key, oracle, "Name")?;
    verify_name(snapshot, short, original.short_key, oracle, "ShortName")
}

fn verify_name(
    snapshot: &ItemDefinitionSnapshot<'_>,
    reference: &PublicNameRef,
    expected_key: &str,
    oracle: &Oracle,
    field: &str,
) -> TestResult {
    let text = snapshot
        .public_name(reference)
        .ok_or_else(|| format!("{field} must resolve in the public-name domain"))?;
    assert!(
        text.key().value().copied() == Some(expected_key),
        "{field} retains the exact original Locale key"
    );
    let forms = text
        .translations()
        .value()
        .and_then(|translations| translations.get(LANGUAGE.code()))
        .ok_or_else(|| format!("{field} has its requested English forms"))?;
    let expected_source = oracle
        .source_text(expected_key)
        .ok_or("the original source text")?;
    let expected_display = oracle
        .canonical_text(expected_key)
        .ok_or("the original display form")?;
    assert!(
        forms.source_text.value().map(std::borrow::Cow::as_ref) == Some(expected_source),
        "{field} source text matches the original global.ini"
    );
    assert!(
        forms.display_text.value().map(std::borrow::Cow::as_ref) == Some(expected_display),
        "{field} display form matches the independently decoded original"
    );
    Ok(())
}
