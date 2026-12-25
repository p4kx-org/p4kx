// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;
use std::path::Path;

use p4kx_extraction::{Archive, CancelToken, Entry};
use rayon::prelude::*;

use crate::catalog_read::original::{AuthoredEntryPath, EntryXml};
use crate::entry_source::EntrySource;
use crate::export_diagnostic::ExportDiagnosticCode;
use crate::export_entry_ledger::EntryOperation;
use crate::export_ledger::{ExportLedger, SourceDisposition};
use crate::shop_entry_read;
use crate::shop_inventory_name;
use crate::shop_inventory_observations::RejectedInventoryPath;
use crate::shop_inventory_path::{DeclarationRead, InventoryStem};
use crate::starmap_index::key;
use crate::starmap_xml::{Node, attribute};
use crate::{CatalogError, ExportAccountingError, Kind};

const FOLDER: &str = "data\\prefabs\\shops\\";
const MAX_PREFAB_LEN: u64 = 64 << 20;
const PROPERTY: &str = "offlineInventory";

/// Inventory selections from the original shop-prefab XML attributes.
#[derive(Debug, Default)]
pub(crate) struct Prefabs {
    pub(crate) ledger: ExportLedger,
    pub(crate) by_entity: HashMap<String, Vec<InventoryStem>>,
    pub(crate) rejected: HashMap<String, Vec<RejectedInventoryPath>>,
    pub(crate) unattributed_declarations: bool,
    pub(crate) listed: usize,
    pub(crate) unreadable: usize,
}

impl Prefabs {
    pub(crate) fn read(
        archive: &Archive,
        cancel: Option<&CancelToken>,
        declarations: DeclarationRead<'_, '_>,
    ) -> Result<Self, CatalogError> {
        let listed: Vec<&Entry> = archive
            .entries()
            .iter()
            .filter(|entry| {
                let path = key(entry.path());
                path.starts_with(FOLDER)
                    && Path::new(&path)
                        .extension()
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("xml"))
            })
            .collect();
        let mut prefabs = Self {
            listed: listed.len(),
            ..Self::default()
        };
        for window in listed.chunks(rayon::current_num_threads()) {
            let scanned = window
                .par_iter()
                .map(|entry| {
                    if cancel.is_some_and(CancelToken::is_cancelled) {
                        return Err(CatalogError::Cancelled);
                    }
                    named(archive, entry, declarations)
                })
                .collect::<Result<Vec<_>, CatalogError>>()?;
            for read in scanned {
                prefabs.retain(read)?;
            }
        }
        if cancel.is_some_and(CancelToken::is_cancelled) {
            return Err(CatalogError::Cancelled);
        }
        Ok(prefabs)
    }

    fn retain(&mut self, read: ReadPrefab) -> Result<(), CatalogError> {
        self.ledger.merge(read.ledger);
        let Some(pairs) = read.pairs else {
            self.unreadable += 1;
            return Ok(());
        };
        for (entity, stem) in pairs {
            insert(self.by_entity.entry(entity).or_default(), stem)?;
        }
        for (entity, path) in read.rejected {
            self.rejected.entry(entity).or_default().push(path);
        }
        self.unattributed_declarations |= read.unattributed_declarations;
        Ok(())
    }
}

fn insert(stems: &mut Vec<InventoryStem>, stem: InventoryStem) -> Result<(), CatalogError> {
    if let Some(held) = stems.iter_mut().find(|held| **held == stem) {
        held.merge(&stem)?;
    } else {
        stems.push(stem);
    }
    Ok(())
}

#[derive(Default)]
struct ReadPrefab {
    pairs: Option<Vec<(String, InventoryStem)>>,
    rejected: Vec<(String, RejectedInventoryPath)>,
    unattributed_declarations: bool,
    ledger: ExportLedger,
}

fn named(
    archive: &Archive,
    entry: &Entry,
    declarations: DeclarationRead<'_, '_>,
) -> Result<ReadPrefab, CatalogError> {
    let capture = declarations.capture();
    let mut read = ReadPrefab::default();
    let source = EntrySource::outer(capture, archive, entry)?
        .operation(EntryOperation::ShopPrefab)
        .dependency();
    let bytes = match shop_entry_read::read(capture, &source, archive, entry, MAX_PREFAB_LEN)? {
        Ok(bytes) => bytes,
        Err(error) => {
            read.ledger.incomplete_inventory(Kind::Shops);
            source.diagnosed(
                &mut read.ledger,
                Kind::Shops,
                SourceDisposition::ReadFailed,
                error.diagnosis(),
            );
            return Ok(read);
        }
    };
    let Ok(xml) = EntryXml::parse(&bytes, capture)? else {
        read.ledger.incomplete_inventory(Kind::Shops);
        source.diagnosed(
            &mut read.ledger,
            Kind::Shops,
            SourceDisposition::ProjectionFailed,
            shop_entry_read::diagnosis(ExportDiagnosticCode::MalformedSource, "PrefabLibrary"),
        );
        return Ok(read);
    };
    let projected = pairs(&xml, declarations)?;
    if let Some(field) = projected.failure {
        source.diagnosed(
            &mut read.ledger,
            Kind::Shops,
            SourceDisposition::ProjectionFailed,
            shop_entry_read::diagnosis(ExportDiagnosticCode::MalformedSource, field),
        );
    } else {
        source.record(&mut read.ledger, Kind::Shops, SourceDisposition::Projected);
    }
    read.pairs = Some(projected.files);
    read.rejected = projected.rejected;
    read.unattributed_declarations = projected.unattributed_declarations;
    Ok(read)
}

#[derive(Default)]
struct Pairs {
    files: Vec<(String, InventoryStem)>,
    rejected: Vec<(String, RejectedInventoryPath)>,
    unattributed_declarations: bool,
    failure: Option<&'static str>,
}

fn pairs(
    xml: &EntryXml<'_, '_, '_>,
    declarations: DeclarationRead<'_, '_>,
) -> Result<Pairs, CatalogError> {
    let mut found = Pairs::default();
    let mut pending = vec![xml.root()];
    while let Some(node) = pending.pop() {
        if node.name().eq_ignore_ascii_case("Object") && attribute(node, "Type") == Some("Entity") {
            let stems = shop_stems(node, xml, declarations)?;
            if stems.invalid {
                found
                    .failure
                    .get_or_insert("EntityComponentShop.offlineInventory");
            }
            if !stems.files.is_empty() || stems.invalid {
                append(&mut found, stems, node, xml, declarations)?;
            }
        }
        pending.extend(node.children());
    }
    Ok(found)
}

fn append<'node>(
    found: &mut Pairs,
    stems: Stems,
    node: impl Node<'node>,
    xml: &EntryXml<'_, '_, '_>,
    declarations: DeclarationRead<'_, '_>,
) -> Result<(), CatalogError> {
    let Some(entity) = attribute(node, "Id").and_then(crypt_guid) else {
        found.failure.get_or_insert("Object.Id");
        found.unattributed_declarations = true;
        return Ok(());
    };
    if stems.files.is_empty() && stems.rejected.is_empty() {
        return Ok(());
    }
    let selectors = if declarations.collects_evidence() {
        let id = xml
            .attribute(node, "Id")?
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        let kind = xml
            .attribute(node, "Type")?
            .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
        Some([id, kind, xml.name(node)?])
    } else {
        None
    };
    let select = |mut path: AuthoredEntryPath| -> Result<AuthoredEntryPath, CatalogError> {
        for selector in selectors.iter().flatten() {
            path = path.selected_by(selector)?;
        }
        Ok(path)
    };
    for (path, stem) in stems.files {
        let path = select(path)?;
        found.files.push((
            entity.clone(),
            InventoryStem::captured(declarations, &path, stem)?,
        ));
    }
    for path in stems.rejected {
        found
            .rejected
            .push((entity.clone(), RejectedInventoryPath::Text(select(path)?)));
    }
    Ok(())
}

#[derive(Default)]
struct Stems {
    files: Vec<(AuthoredEntryPath, String)>,
    rejected: Vec<AuthoredEntryPath>,
    invalid: bool,
}

fn shop_stems<'node>(
    object: impl Node<'node>,
    xml: &EntryXml<'_, '_, '_>,
    declarations: DeclarationRead<'_, '_>,
) -> Result<Stems, CatalogError> {
    let mut found = Stems::default();
    for properties in object
        .children()
        .filter(|child| child.name().eq_ignore_ascii_case("PropertiesDataCore"))
    {
        for component in properties
            .children()
            .filter(|child| child.name().eq_ignore_ascii_case("EntityComponentShop"))
        {
            for (ordinal, (_, value)) in
                component.attributes().enumerate().filter(|(_, (name, _))| {
                    name.get(..PROPERTY.len())
                        .is_some_and(|head| head.eq_ignore_ascii_case(PROPERTY))
                })
            {
                if value.trim().is_empty() {
                    continue;
                }
                let stem = shop_inventory_name::stem(value);
                if stem.is_none() {
                    found.invalid = true;
                    if !declarations.retains_candidates() {
                        continue;
                    }
                }
                let mut path = xml
                    .projected_attribute_at(component, ordinal)?
                    .ok_or(ExportAccountingError::ConflictingSourceDatum)?;
                if declarations.collects_evidence() {
                    path = path
                        .selected_by(&xml.name(properties)?)?
                        .selected_by(&xml.name(component)?)?;
                }
                if let Some(stem) = stem {
                    found.files.push((path, stem));
                } else {
                    found.rejected.push(path);
                }
            }
        }
    }
    Ok(found)
}

/// Returns the lower-case `CryGUID` of the editor `Id` `{AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE}`:
/// `CCCCBBBB-AAAA(first four)-AAAA(last four)-` and the bytes `DDDDEEEEEEEEEEEE` reversed.
fn crypt_guid(id: &str) -> Option<String> {
    let hex: String = id
        .trim_matches(['{', '}'])
        .chars()
        .filter(|c| *c != '-')
        .collect::<String>()
        .to_ascii_lowercase();
    if hex.len() != 32 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let (a, rest) = hex.split_at(8);
    let (b, rest) = rest.split_at(4);
    let (c, tail) = rest.split_at(4);
    let reversed: String = (0..tail.len() / 2)
        .rev()
        .map(|at| &tail[at * 2..at * 2 + 2])
        .collect();
    Some(format!(
        "{c}{b}-{}-{}-{}-{}",
        &a[..4],
        &a[4..],
        &reversed[..4],
        &reversed[4..]
    ))
}

#[cfg(test)]
mod tests {
    use super::crypt_guid;

    #[test]
    fn the_editor_id_becomes_the_container_guid() {
        assert_eq!(
            crypt_guid("{9730AC77-4077-4DCE-B700-273B6B917450}").as_deref(),
            Some("4dce4077-9730-ac77-5074-916b3b2700b7")
        );
        assert_eq!(crypt_guid("{9730AC77-4077}"), None);
        assert_eq!(crypt_guid("{ZZ30AC77-4077-4DCE-B700-273B6B917450}"), None);
    }
}
