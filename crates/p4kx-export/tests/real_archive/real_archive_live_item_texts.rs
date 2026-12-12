// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::{
    CatalogOptions, CatalogPublicationMode, CatalogSummary, Compression, Kind, Language,
};
use p4kx_extraction::{
    Archive, ArchiveWatch, DataForge, DataForgeEntry, Filter, LocalizationSet, Record, RecordTree,
    StructValue, Value as Original, is_placeholder_key,
};
use serde_json::Value;

use super::{
    ItemPresentationIndex, TestResult, TextDomain, TextIndex, TextReferenceShape, TextTarget,
    localization, record_index,
};
use crate::catalog_v3_consumer;
use crate::real_archive_shop_inventory_v3::verify_build;
use crate::real_archive_text_oracle::Oracle;
use crate::real_archive_verification::print_line;

#[path = "real_archive_installed_all_item_texts.rs"]
mod all_languages;

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn installed_live_item_texts_match_original_record_and_languages() -> TestResult<()> {
    let path = std::env::var("P4KX_CATALOG_ITEM_TEXT_RECORD")
        .map_err(|_| "configure the exact original Item Record path")?;
    let filter = Filter::parse(&format!("*{path}"))?;
    let archive = Archive::open_with_key(
        p4kx_testkit::real_archive_path()?,
        Some(p4kx_testkit::real_archive_key()?),
    )?;
    let watch = ArchiveWatch::new(&archive);
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let original = selected_item(&forge, &filter, &path)?;
    let (_, catalog) = selected_catalog(&archive, &entry, &filter)?;
    if catalog.pointer("/source/channel").and_then(Value::as_str) != Some("LIVE") {
        return Err("select the installed LIVE Channel".into());
    }
    verify_build(&archive, &catalog)?;
    let locales = LocalizationSet::read(&archive, &[Language::English, Language::German])?;
    let oracles = [
        ("en", Oracle::of(&locales, Language::English)?),
        ("de", Oracle::of(&locales, Language::German)?),
    ];
    let keys = with_item_texts(&original, &catalog, |targets| {
        let mut german_resolved = false;
        for target in targets {
            german_resolved |= compare_locale(target, &oracles)?;
        }
        if !german_resolved {
            return Err(
                "select an Item with at least one nonempty original German translation".into(),
            );
        }
        Ok(targets.len())
    })?;
    watch
        .check()
        .map_err(|_| "LIVE Archive changed during Item text comparison")?;
    print_line(&format!(
        "LIVE Item text witness: {keys} original keys, en/de source and display forms"
    ));
    Ok(())
}

fn selected_catalog(
    archive: &Archive,
    entry: &DataForgeEntry,
    filter: &Filter,
) -> TestResult<(CatalogSummary, Value)> {
    let options = CatalogOptions {
        filter: Some(filter),
        publication_mode: CatalogPublicationMode::DiagnosticPartial,
        ..CatalogOptions::new(UNIX_EPOCH)
    };
    let (summary, payload) = p4kx_export::write_catalog_from(
        archive,
        entry,
        options.with_full_provenance(),
        Compression::None,
        || Ok(Vec::new()),
    )?;
    let catalog = serde_json::from_slice(&payload)?;
    Ok((summary, catalog))
}

fn selected_item<'f>(
    forge: &'f DataForge<'f>,
    filter: &Filter,
    path: &str,
) -> TestResult<RecordTree<'f>> {
    Ok(selected_record(forge, filter, path)?.tree()?)
}

fn selected_record<'f>(
    forge: &'f DataForge<'f>,
    filter: &Filter,
    path: &str,
) -> TestResult<Record<'f>> {
    let mut accepted = forge
        .records()
        .filter(|record| record.record_path().is_ok_and(|path| filter.matches(path)));
    let record = accepted.next().ok_or("no selected Item Record")?;
    if record.record_path()? != path
        || record.type_name()? != "EntityClassDefinition"
        || accepted.next().is_some()
    {
        return Err("the exact Item path must admit one physical Entity Record".into());
    }
    Ok(record)
}

fn with_item_texts<T>(
    original: &RecordTree<'_>,
    catalog: &Value,
    inspect: impl FnOnce(&[&TextTarget<'_>]) -> TestResult<T>,
) -> TestResult<T> {
    let [item] = catalog_v3_consumer::rows(catalog, Kind::Items)?.as_slice() else {
        return Err("the selected original Record must produce one Item".into());
    };
    let Some(Original::Array(source_components)) = original.field("Components") else {
        return Err("the selected Item must have an original Components array".into());
    };
    if record_index(item)? != u64::from(original.record_index()) {
        return Err("the Item projection selects a different physical Record".into());
    }
    let presentations = ItemPresentationIndex::new(catalog)?;
    let components = presentations.components(item)?;
    let texts = TextIndex::new(catalog)?;
    let (source, wire) = first_slot(
        source_components,
        components,
        "SAttachableComponentParams",
        "attachment",
    )?
    .ok_or("the selected Item needs an original attachment")?;
    let original_locale = original_attachment_localization(source)
        .ok_or("the selected Item needs authored attachment Localization")?;
    let catalog_locale = localization(wire)?.ok_or("the authored Item localization was omitted")?;
    let mut targets = Vec::new();
    for (field, carrier, domain) in [
        ("Name", "name", TextDomain::PublicName),
        ("Description", "description", TextDomain::GameText),
    ] {
        targets.push(item_text_target(
            original_locale.field(field),
            catalog_locale.get(carrier),
            &texts,
            domain,
        )?);
    }
    targets.extend(item_short_name_target(
        original_locale,
        catalog_locale,
        &texts,
    )?);
    if let Some((source, wire)) = first_slot(
        source_components,
        components,
        "SCItemPurchasableParams",
        "purchasable",
    )? {
        targets.push(item_text_target(
            source.field("displayType"),
            wire.pointer("/value/displayType"),
            &texts,
            TextDomain::GameText,
        )?);
        targets.extend(purchase_name_target(source, wire, &texts)?);
    }
    inspect(&targets)
}

fn original_attachment_localization<'record, 'source>(
    component: &'record StructValue<'source>,
) -> Option<&'record StructValue<'source>> {
    let Original::Struct(definition) = component.field("AttachDef")? else {
        return None;
    };
    let Original::Struct(localization) = definition.field("Localization")? else {
        return None;
    };
    Some(localization)
}

fn nonempty_locale(value: Option<&Original<'_>>) -> bool {
    matches!(value, Some(Original::Locale(key)) if !key.is_empty() && !is_placeholder_key(key))
}

fn item_short_name_target<'index, 'catalog>(
    original: &StructValue<'_>,
    catalog: &Value,
    texts: &'index TextIndex<'catalog>,
) -> TestResult<Option<&'index TextTarget<'catalog>>> {
    let source = original.field("ShortName");
    let carrier = catalog
        .get("shortName")
        .ok_or("the Item short name lacks a sourced carrier")?;
    if nonempty_locale(source) {
        return item_text_target(source, Some(carrier), texts, TextDomain::PublicName).map(Some);
    }
    if catalog_v3_consumer::source_value(carrier)?.is_some() {
        return Err("the Catalog invented an Item short name".into());
    }
    Ok(None)
}

fn purchase_name_target<'index, 'catalog>(
    source: &StructValue<'_>,
    wire: &Value,
    texts: &'index TextIndex<'catalog>,
) -> TestResult<Option<&'index TextTarget<'catalog>>> {
    let carrier = wire
        .pointer("/value/displayName")
        .ok_or("the Purchasable name lacks a sourced carrier")?;
    if let Some(original) = source.field("displayName") {
        return item_text_target(Some(original), Some(carrier), texts, TextDomain::PublicName)
            .map(Some);
    }
    if catalog_v3_consumer::source_value(carrier)?.is_some()
        || carrier.get("state").and_then(Value::as_str) != Some("absent")
    {
        return Err("the Catalog invented a Purchasable name".into());
    }
    Ok(None)
}

fn first_slot<'a, 'f>(
    original: &'a [Original<'f>],
    exported: &'a [Value],
    source_type: &str,
    kind: &str,
) -> TestResult<Option<(&'a StructValue<'f>, &'a Value)>> {
    let original = original.iter().enumerate().find_map(|(ordinal, value)| {
        if let Original::Struct(value) = value
            && value.type_name() == source_type
        {
            Some((ordinal, value))
        } else {
            None
        }
    });
    let exported = exported
        .iter()
        .find(|row| row.get("kind").and_then(Value::as_str) == Some(kind));
    match (original, exported) {
        (None, None) => Ok(None),
        (Some((ordinal, original)), Some(exported))
            if exported
                .pointer("/componentOrdinal/value")
                .and_then(Value::as_u64)
                == Some(u64::try_from(ordinal)?)
                && exported
                    .pointer("/sourceType/value")
                    .and_then(Value::as_str)
                    == Some(source_type) =>
        {
            Ok(Some((original, exported)))
        }
        _ => Err(format!("the first {kind} disagrees with the original Item slot").into()),
    }
}

fn item_text_target<'index, 'catalog>(
    original: Option<&Original<'_>>,
    carrier: Option<&Value>,
    texts: &'index TextIndex<'catalog>,
    domain: TextDomain,
) -> TestResult<&'index TextTarget<'catalog>> {
    let Some(Original::Locale(key)) = original else {
        return Err("select an Item with original Locale fields".into());
    };
    let target = texts
        .reference(
            carrier.ok_or("the original Locale lacks a carrier")?,
            domain,
            TextReferenceShape::Required,
        )?
        .ok_or("the original Locale lacks a text reference")?;
    if target.key != *key {
        return Err("the text reference changed the original Locale key".into());
    }
    Ok(target)
}

fn compare_locale(target: &TextTarget<'_>, oracles: &[(&str, Oracle)]) -> TestResult<bool> {
    let lookup = (!is_placeholder_key(target.key)).then_some(target.key);
    let mut german_resolved = false;
    for (language, oracle) in oracles {
        let expected_source = lookup.and_then(|key| oracle.source_text(key));
        let expected_display = lookup.and_then(|key| oracle.canonical_text(key));
        if target.raw(language)?.as_str() != expected_source
            || target.shown(language)?.as_str() != expected_display
        {
            return Err(format!(
                "the Item Locale differs from independently read {language} texts"
            )
            .into());
        }
        german_resolved |=
            *language == "de" && expected_display.is_some_and(|text| !text.is_empty());
    }
    Ok(german_resolved)
}
