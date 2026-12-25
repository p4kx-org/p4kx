// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{BTreeMap, HashMap};

use p4kx_extraction::cryxml::SourceElement;
use p4kx_extraction::model::SocContainerDescriptor;
use p4kx_extraction::{
    Archive, CancelToken, DataForge, Entry, EntryOrigin, EvidenceStatus, Guid, SourceEncryption,
};

use super::{
    HarvestConfigCandidate, HarvestConfigReference, HarvestContainer, HarvestEntity,
    HarvestPlacement, HarvestPlacementLink, HarvestPlacements,
};
use crate::catalog_queries::asset_query::{self, AssetReadError};
use crate::catalog_queries::loot::LootDefinitionKind;
use crate::catalog_query_session;
use crate::{CatalogError, Kind, loot_container_source, loot_entxml, starmap_index, starmap_read};

const HARVEST_CLASS: &str = "HarvestableStreamableObjectContainer";

pub(super) trait Marker: Sized {
    fn document(origin: &EntryOrigin) -> Self;
    fn identity() -> Self;
    fn retained(&self) -> Self;
    fn joined(&self, other: &Self) -> Self;
}

impl Marker for SourceEncryption {
    fn document(origin: &EntryOrigin) -> Self {
        origin.encryption()
    }

    fn identity() -> Self {
        Self::Unencrypted
    }

    fn retained(&self) -> Self {
        *self
    }

    fn joined(&self, other: &Self) -> Self {
        self.combine(*other)
    }
}

impl Marker for EvidenceStatus {
    fn document(_: &EntryOrigin) -> Self {
        Self::Unassessed
    }

    fn identity() -> Self {
        Self::Unassessed
    }

    fn retained(&self) -> Self {
        Self::Unassessed
    }

    fn joined(&self, _: &Self) -> Self {
        Self::Unassessed
    }
}

struct EntityMatches<M> {
    indices: Vec<usize>,
    encryption: M,
}

impl<M: Marker> Default for EntityMatches<M> {
    fn default() -> Self {
        Self {
            indices: Vec::new(),
            encryption: M::identity(),
        }
    }
}

pub(super) fn placements<M: Marker>(
    archive: &Archive,
    entry_index: usize,
    data_forge_encryption: M,
    forge: &DataForge<'_>,
    cancel: Option<&CancelToken>,
) -> Result<HarvestPlacements<M>, AssetReadError> {
    let outer = asset_query::selected(archive, entry_index, "socpak")?;
    let container = archive.open_container(outer)?;
    let descriptor_entry = descriptor_entry(&container, outer)?;
    let descriptor_index = descriptor_entry.index();
    let (origin, bytes) = asset_query::verified_payload(&container, descriptor_entry, cancel)?;
    let descriptor_encryption = M::document(&origin);
    let descriptor = SocContainerDescriptor::parse(&bytes)?;
    let index = starmap_index::Index::new(archive);
    let mut owners = HashMap::<Guid, usize>::new();
    let mut matches = HashMap::new();
    let mut placements = Vec::new();
    for child in descriptor.children() {
        catalog_query_session::checkpoint(cancel)?;
        let element = child.element();
        let owner_guids = asset_query::values(element, "guid");
        let harvestable = is_harvestable(element);
        for id in owner_guids.iter().filter_map(|s| guid(s)) {
            *owners.entry(id).or_default() += 1;
            if harvestable {
                matches.entry(id).or_default();
            }
        }
        if !harvestable {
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
            entity_indices_encryption: descriptor_encryption.retained(),
            link: HarvestPlacementLink::InvalidOwner,
            link_encryption: descriptor_encryption.retained(),
        });
    }
    let entities = entities(
        &container,
        &index,
        forge,
        &data_forge_encryption,
        &mut matches,
        cancel,
    )?;
    let mut result = HarvestPlacements {
        entry_index,
        descriptor_index,
        descriptor_encryption,
        data_forge_encryption,
        placements,
        entities,
    };
    match_owners(&mut result, &owners, &matches, cancel)?;
    Ok(result)
}

fn match_owners<M: Marker>(
    result: &mut HarvestPlacements<M>,
    owners: &HashMap<Guid, usize>,
    matches: &HashMap<Guid, EntityMatches<M>>,
    cancel: Option<&CancelToken>,
) -> Result<(), AssetReadError> {
    for placement in &mut result.placements {
        catalog_query_session::checkpoint(cancel)?;
        for id in placement.owner_guids.iter().filter_map(|s| guid(s)) {
            if let Some(rows) = matches.get(&id) {
                placement.entity_indices.extend_from_slice(&rows.indices);
                placement.entity_indices_encryption =
                    placement.entity_indices_encryption.joined(&rows.encryption);
            }
        }
        placement.entity_indices.sort_unstable();
        placement.entity_indices.dedup();
        (placement.link, placement.link_encryption) = resolve(
            placement,
            owners,
            &result.entities,
            result.descriptor_encryption.retained(),
        );
    }
    Ok(())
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

fn entities<M: Marker>(
    container: &Archive,
    index: &starmap_index::Index<'_>,
    forge: &DataForge<'_>,
    data_forge_encryption: &M,
    matches: &mut HashMap<Guid, EntityMatches<M>>,
    cancel: Option<&CancelToken>,
) -> Result<BTreeMap<usize, HarvestEntity<M>>, AssetReadError> {
    let mut entities = BTreeMap::new();
    for entry in container
        .entries()
        .iter()
        .filter(|entry| loot_container_source::is_entity_file(entry.path()))
    {
        let (origin, bytes) = asset_query::verified_payload(container, entry, cancel)?;
        let encryption = M::document(&origin);
        let document = asset_query::document(entry, &bytes, "Entity")?;
        let root = document.root();
        let owner_guids = asset_query::values(root, "EntityCryGUID");
        let mut retain = false;
        for id in owner_guids.iter().filter_map(|s| guid(s)) {
            if let Some(rows) = matches.get_mut(&id) {
                rows.indices.push(entry.index());
                rows.encryption = rows.encryption.joined(&encryption);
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
                        entity.configs.push(config(
                            forge,
                            value,
                            &entity.encryption,
                            data_forge_encryption,
                            cancel,
                        )?);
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

fn config<M: Marker>(
    forge: &DataForge<'_>,
    value: String,
    entity_encryption: &M,
    data_forge_encryption: &M,
    cancel: Option<&CancelToken>,
) -> Result<HarvestConfigReference<M>, AssetReadError> {
    let mut records = Vec::new();
    let mut records_encryption = entity_encryption.retained();
    if let Some(id) = guid(&value) {
        records_encryption = records_encryption.joined(data_forge_encryption);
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
        records_encryption,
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

fn resolve<M: Marker>(
    placement: &HarvestPlacement<M>,
    owners: &HashMap<Guid, usize>,
    entities: &BTreeMap<usize, HarvestEntity<M>>,
    descriptor_encryption: M,
) -> (HarvestPlacementLink, M) {
    use HarvestPlacementLink as Link;
    let owner = match placement.owner_guids.as_slice() {
        [] => return (Link::InvalidOwner, descriptor_encryption),
        [value] => guid(value),
        _ => return (Link::AmbiguousOwner, descriptor_encryption),
    };
    let Some(owner) = owner else {
        return (Link::InvalidOwner, descriptor_encryption);
    };
    if owners.get(&owner) != Some(&1) {
        return (Link::AmbiguousOwner, descriptor_encryption);
    }
    let matched = placement.entity_indices_encryption.retained();
    let entity = match placement.entity_indices.as_slice() {
        [] => return (Link::MissingEntity, matched),
        [entry] => match entities.get(entry) {
            Some(entity) => entity,
            None => return (Link::MissingEntity, matched),
        },
        _ => return (Link::AmbiguousOwner, matched),
    };
    if entity.owner_guids.len() != 1 {
        return (Link::AmbiguousOwner, matched);
    }
    match (target(&placement.containers), target(&entity.containers)) {
        (Err(reason), _) | (_, Err(reason)) => return (reason, matched),
        (Ok(a), Ok(b)) if a != b => return (Link::DifferentContainer, matched),
        _ => {}
    }
    resolve_config(&entity.configs, matched)
}

fn resolve_config<M: Marker>(
    configs: &[HarvestConfigReference<M>],
    matched: M,
) -> (HarvestPlacementLink, M) {
    use HarvestPlacementLink as Link;
    let config = match configs {
        [] => return (Link::MissingConfig, matched),
        [only] => only,
        _ => return (Link::AmbiguousConfig, matched),
    };
    if guid(&config.guid).is_none() {
        return (Link::InvalidConfig, matched);
    }
    let link = match config.records.as_slice() {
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
    };
    (link, matched.joined(&config.records_encryption))
}
