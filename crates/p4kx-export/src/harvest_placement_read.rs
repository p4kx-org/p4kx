// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, HashMap};

use p4kx_extraction::cryxml::SourceElement;
use p4kx_extraction::model::SocContainerDescriptor;
use p4kx_extraction::{Archive, CancelToken, DataForge, Entry, Guid, SourceEncryption};

use super::{
    HarvestConfigCandidate, HarvestConfigReference, HarvestContainer, HarvestEntity,
    HarvestPlacement, HarvestPlacementLink, HarvestPlacements,
};
use crate::catalog_queries::asset_query::{self, AssetReadError};
use crate::catalog_queries::loot::LootDefinitionKind;
use crate::catalog_query_session;
use crate::{CatalogError, Kind, loot_container_source, loot_entxml, starmap_index, starmap_read};

const HARVEST_CLASS: &str = "HarvestableStreamableObjectContainer";

pub(super) fn placements(
    archive: &Archive,
    entry_index: usize,
    data_forge_encryption: SourceEncryption,
    forge: &DataForge<'_>,
    cancel: Option<&CancelToken>,
) -> Result<HarvestPlacements, AssetReadError> {
    let outer = asset_query::selected(archive, entry_index, "socpak")?;
    let container = archive.open_container(outer)?;
    let descriptor_entry = descriptor_entry(&container, outer)?;
    let descriptor_index = descriptor_entry.index();
    let (descriptor_encryption, bytes) =
        asset_query::payload(&container, descriptor_entry, cancel)?;
    let descriptor = SocContainerDescriptor::parse(&bytes)?;
    let index = starmap_index::Index::new(archive);
    let mut owners = HashMap::<Guid, usize>::new();
    let mut placements = Vec::new();
    for child in descriptor.children() {
        catalog_query_session::checkpoint(cancel)?;
        let element = child.element();
        let owner_guids = asset_query::values(element, "guid");
        for id in owner_guids.iter().filter_map(|s| guid(s)) {
            *owners.entry(id).or_default() += 1;
        }
        if !is_harvestable(element) {
            continue;
        }
        placements.push(HarvestPlacement {
            ordinal: child.ordinal(),
            owner_guids,
            external: asset_query::values(element, "external"),
            positions: asset_query::values(element, "pos"),
            rotations: asset_query::values(element, "rot"),
            containers: containers(element, "name", &index),
            entity_indices: Vec::new(),
            link: HarvestPlacementLink::InvalidOwner,
        });
    }
    let mut matches = HashMap::<Guid, Vec<usize>>::new();
    for placement in &placements {
        for id in placement.owner_guids.iter().filter_map(|s| guid(s)) {
            matches.entry(id).or_default();
        }
    }
    let entities = entities(&container, &index, forge, &mut matches, cancel)?;
    for placement in &mut placements {
        catalog_query_session::checkpoint(cancel)?;
        for id in placement.owner_guids.iter().filter_map(|s| guid(s)) {
            if let Some(rows) = matches.get(&id) {
                placement.entity_indices.extend(rows);
            }
        }
        placement.entity_indices.sort_unstable();
        placement.entity_indices.dedup();
        placement.link = resolve(placement, &owners, &entities);
    }
    Ok(HarvestPlacements {
        entry_index,
        descriptor_index,
        descriptor_encryption,
        data_forge_encryption,
        placements,
        entities,
    })
}

fn descriptor_entry<'a>(
    container: &'a Archive,
    outer: &Entry,
) -> Result<&'a Entry, AssetReadError> {
    let candidates = starmap_read::named_descriptors(container, outer)
        .map_err(|_| AssetReadError::Path(outer.path().to_owned()))?
        .collect::<Vec<_>>();
    match candidates.as_slice() {
        [only] => Ok(*only),
        _ => Err(AssetReadError::DescriptorSelection(
            candidates.into_iter().map(Entry::index).collect(),
        )),
    }
}

fn is_harvestable(element: SourceElement<'_>) -> bool {
    asset_query::values(element, "class")
        .iter()
        .any(|s| s == HARVEST_CLASS)
        || asset_query::children(element, "InstanceMetadata").any(|(_, meta)| {
            asset_query::children(meta, "HarvestableComponent")
                .next()
                .is_some()
        })
}

fn entities(
    container: &Archive,
    index: &starmap_index::Index<'_>,
    forge: &DataForge<'_>,
    matches: &mut HashMap<Guid, Vec<usize>>,
    cancel: Option<&CancelToken>,
) -> Result<BTreeMap<usize, HarvestEntity>, AssetReadError> {
    let mut entities = BTreeMap::new();
    for entry in container
        .entries()
        .iter()
        .filter(|entry| loot_container_source::is_entity_file(entry.path()))
    {
        let (encryption, bytes) = asset_query::payload(container, entry, cancel)?;
        let document = asset_query::document(entry, &bytes, "Entity")?;
        let root = document.root();
        let owner_guids = asset_query::values(root, "EntityCryGUID");
        let mut retain = false;
        for id in owner_guids.iter().filter_map(|s| guid(s)) {
            if let Some(rows) = matches.get_mut(&id) {
                rows.push(entry.index());
                retain = true;
            }
        }
        let mut entity = HarvestEntity {
            encryption,
            owner_guids,
            positions: asset_query::values(root, "Pos"),
            rotations: asset_query::values(root, "Rotate"),
            containers: Vec::new(),
            configs: Vec::new(),
        };
        for (_, properties) in asset_query::children(root, "PropertiesDataCore") {
            for (_, object) in asset_query::children(properties, "EntityComponentObjectContainer") {
                entity.containers.extend(containers(
                    object,
                    loot_entxml::CONTAINER_ATTRIBUTE,
                    index,
                ));
            }
            for (_, harvest) in asset_query::children(properties, "HarvestableComponent") {
                retain = true;
                for (_, base) in asset_query::children(harvest, "looseSubConfigBase") {
                    for value in asset_query::values(base, loot_entxml::CONFIG_ATTRIBUTE) {
                        entity.configs.push(config(forge, value, cancel)?);
                    }
                }
            }
        }
        if retain {
            entities.insert(entry.index(), entity);
        }
    }
    Ok(entities)
}

fn containers(
    element: SourceElement<'_>,
    name: &str,
    index: &starmap_index::Index<'_>,
) -> Vec<HarvestContainer> {
    asset_query::values(element, name)
        .into_iter()
        .map(|path| HarvestContainer {
            entries: index
                .exact_normalized_candidates(&starmap_index::root_key(&path))
                .to_vec(),
            path,
        })
        .collect()
}

fn guid(value: &str) -> Option<Guid> {
    let literal = value
        .strip_prefix('{')
        .and_then(|s| s.strip_suffix('}'))
        .unwrap_or(value);
    literal.parse().ok().filter(|id| *id != Guid::default())
}

fn config(
    forge: &DataForge<'_>,
    value: String,
    cancel: Option<&CancelToken>,
) -> Result<HarvestConfigReference, AssetReadError> {
    let mut records = Vec::new();
    if let Some(id) = guid(&value) {
        for record in forge.records_by_guid(id) {
            catalog_query_session::checkpoint(cancel)?;
            records.push(HarvestConfigCandidate {
                record_index: record.index(),
                type_name: record
                    .type_name()
                    .map_err(CatalogError::DataForge)?
                    .to_owned(),
            });
        }
    }
    Ok(HarvestConfigReference {
        guid: value,
        records,
    })
}

const fn target(containers: &[HarvestContainer]) -> Result<usize, HarvestPlacementLink> {
    use HarvestPlacementLink as Link;
    let container = match containers {
        [] => return Err(Link::MissingContainer),
        [only] => only,
        _ => return Err(Link::AmbiguousContainer),
    };
    match container.entries.as_slice() {
        [] => Err(Link::MissingContainer),
        [only] => Ok(*only),
        _ => Err(Link::AmbiguousContainer),
    }
}

fn resolve(
    placement: &HarvestPlacement,
    owners: &HashMap<Guid, usize>,
    entities: &BTreeMap<usize, HarvestEntity>,
) -> HarvestPlacementLink {
    use HarvestPlacementLink as Link;
    let owner = match placement.owner_guids.as_slice() {
        [] => return Link::InvalidOwner,
        [value] => guid(value),
        _ => return Link::AmbiguousOwner,
    };
    let Some(owner) = owner else {
        return Link::InvalidOwner;
    };
    if owners.get(&owner) != Some(&1) {
        return Link::AmbiguousOwner;
    }
    let entity = match placement.entity_indices.as_slice() {
        [] => return Link::MissingEntity,
        [entry] => match entities.get(entry) {
            Some(entity) => entity,
            None => return Link::MissingEntity,
        },
        _ => return Link::AmbiguousOwner,
    };
    if entity.owner_guids.len() != 1 {
        return Link::AmbiguousOwner;
    }
    match (target(&placement.containers), target(&entity.containers)) {
        (Err(reason), _) | (_, Err(reason)) => return reason,
        (Ok(a), Ok(b)) if a != b => return Link::DifferentContainer,
        _ => {}
    }
    let config = match entity.configs.as_slice() {
        [] => return Link::MissingConfig,
        [only] => only,
        _ => return Link::AmbiguousConfig,
    };
    if guid(&config.guid).is_none() {
        return Link::InvalidConfig;
    }
    match config.records.as_slice() {
        [] => Link::MissingRecord,
        [only]
            if LootDefinitionKind::kind_for_type(&only.type_name)
                == Some(Kind::SubHarvestableMultiConfigs) =>
        {
            Link::Resolved {
                record_index: only.record_index,
            }
        }
        [_] => Link::WrongRecordType,
        _ => Link::AmbiguousConfig,
    }
}
