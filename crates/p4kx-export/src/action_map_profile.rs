// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::OnceCell;
use std::io::Read;

use p4kx_extraction::cryxml::{
    self, SourceAttribute, SourceAttributePosition, SourceDocument, SourceElement,
    SourceElementPosition, SourceReadError, SourceReadOptions,
};
use p4kx_extraction::{Archive, Entry, EntryOrigin, find_entry};

use crate::action_map::{
    ACTION_MAP_PROFILE_PATH, Action, ActionMap, ActionMapError, ActionMaps, Binding, Device,
    MAX_PROFILE_LEN,
};

/// Action maps and the physical coordinates from the same profile parse.
#[derive(Debug)]
pub struct ActionMapProfile {
    maps: ActionMaps,
    pub(crate) origin: Option<EntryOrigin>,
    pub(crate) root: SourceElementPosition,
    pub(crate) sites: Vec<MapSites>,
}

impl ActionMapProfile {
    /// Reads the same selected profile as the action-map exporter.
    ///
    /// # Errors
    /// Returns an error if the profile is missing, exceeds the input limit or cannot be read.
    pub fn read(archive: &Archive) -> Result<Self, ActionMapError> {
        let (entry, bytes) = profile_bytes(archive)?;
        let document = parse_document(&bytes)?;
        let root = document.root();
        let (maps, sites) = collect_maps(root, Some(&bytes));
        Ok(Self {
            maps,
            origin: archive.entry_origin(entry),
            root: root.position(),
            sites,
        })
    }

    /// Borrows the parsed maps and bindings.
    #[must_use]
    pub const fn maps(&self) -> &ActionMaps {
        &self.maps
    }
}

pub(crate) fn profile_bytes(archive: &Archive) -> Result<(&Entry, Vec<u8>), ActionMapError> {
    let entry = find_entry(archive, ACTION_MAP_PROFILE_PATH).ok_or(ActionMapError::NotFound)?;
    let size = entry.uncompressed_size();
    if size > MAX_PROFILE_LEN {
        return Err(ActionMapError::TooLarge { size });
    }
    let mut bytes = Vec::new();
    archive
        .open_entry(entry)
        .map_err(ActionMapError::Open)?
        .take(MAX_PROFILE_LEN)
        .read_to_end(&mut bytes)
        .map_err(ActionMapError::Read)?;
    Ok((entry, bytes))
}

fn parse_document(bytes: &[u8]) -> Result<SourceDocument<'_>, ActionMapError> {
    let options = SourceReadOptions::default().with_open_text_depth_limit(cryxml::MAX_TEXT_DEPTH);
    SourceDocument::parse(bytes, options).map_err(|error| match error {
        SourceReadError::CryXml(error) => ActionMapError::Xml(error),
        other => ActionMapError::Text(other.to_string()),
    })
}

pub(crate) fn parse_values(bytes: &[u8]) -> Result<ActionMaps, ActionMapError> {
    let document = parse_document(bytes)?;
    Ok(collect_maps(document.root(), None).0)
}

fn collect_maps(root: SourceElement<'_>, evidence: Option<&[u8]>) -> (ActionMaps, Vec<MapSites>) {
    let mut maps = Vec::new();
    let mut sites = Vec::new();
    for map in named(root, "actionmap") {
        if let Some((parsed, source)) = read_map(map, evidence) {
            maps.push(parsed);
            sites.extend(source);
        }
    }
    (ActionMaps { maps }, sites)
}

#[derive(Debug)]
pub(crate) struct MapSites {
    pub(crate) node: SourceElementPosition,
    pub(crate) name: AttributeSite,
    pub(crate) label: Option<AttributeSite>,
    pub(crate) actions: Vec<ActionSites>,
}

#[derive(Debug)]
pub(crate) struct ActionSites {
    pub(crate) node: SourceElementPosition,
    pub(crate) name: AttributeSite,
    pub(crate) label: Option<AttributeSite>,
    pub(crate) ui_description: Option<AttributeSite>,
    pub(crate) mode: Option<AttributeSite>,
    pub(crate) bindings: Vec<BindingSites>,
}

#[derive(Debug)]
pub(crate) struct BindingSites {
    pub(crate) input: AttributeSite,
    pub(crate) device: DeviceSite,
    pub(crate) mode: Option<AttributeSite>,
    pub(crate) inherited: bool,
}

#[derive(Debug)]
pub(crate) enum DeviceSite {
    Attribute,
    Element(SourceElementPosition),
}

#[derive(Debug, Clone)]
pub(crate) struct AttributeSite {
    pub(crate) position: SourceAttributePosition,
    pub(crate) converted: bool,
}

struct Attribute<'xml> {
    value: &'xml str,
    source: SourceAttribute<'xml>,
    converted: OnceCell<bool>,
}

fn named<'xml>(
    node: SourceElement<'xml>,
    name: &'static str,
) -> impl Iterator<Item = SourceElement<'xml>> {
    node.elements()
        .filter(move |child| child.name().eq_ignore_ascii_case(name))
}

fn text<'xml>(node: SourceElement<'xml>, name: &str) -> Option<Attribute<'xml>> {
    let mut attribute = authored_text(node, name)?;
    let value = attribute.value.trim();
    if value.is_empty() {
        return None;
    }
    attribute.value = value;
    Some(attribute)
}

fn authored_text<'xml>(node: SourceElement<'xml>, name: &str) -> Option<Attribute<'xml>> {
    let attribute = node
        .attributes()
        .find(|attribute| attribute.name().eq_ignore_ascii_case(name))?;
    Some(Attribute {
        value: attribute.value(),
        source: attribute,
        converted: OnceCell::new(),
    })
}

impl Attribute<'_> {
    fn site(&self, bytes: &[u8]) -> AttributeSite {
        AttributeSite {
            position: self.source.position().clone(),
            converted: *self.converted.get_or_init(|| self.was_converted(bytes)),
        }
    }

    fn was_converted(&self, bytes: &[u8]) -> bool {
        let attribute = &self.source;
        if self.value.len() != attribute.value().len() {
            return true;
        }
        match attribute.position() {
            SourceAttributePosition::Text(range) => bytes
                .get(range.clone())
                .and_then(|raw| std::str::from_utf8(raw).ok())
                .and_then(|raw| raw.split_once('='))
                .map(|(_, raw)| raw.trim_start())
                .and_then(|raw| raw.get(1..raw.len().saturating_sub(1)))
                .is_some_and(|raw| raw != attribute.value()),
            SourceAttributePosition::CryXml { .. } => true,
            _ => false,
        }
    }
}

fn read_map(
    node: SourceElement<'_>,
    evidence: Option<&[u8]>,
) -> Option<(ActionMap, Option<MapSites>)> {
    let name = text(node, "name")?;
    let label = text(node, "UILabel").or_else(|| text(node, "UILable"));
    let mut actions = Vec::new();
    let mut action_sites = Vec::new();
    for action in named(node, "action") {
        if let Some((parsed, source)) = read_action(action, evidence) {
            actions.push(parsed);
            action_sites.extend(source);
        }
    }
    Some((
        ActionMap {
            name: name.value.to_owned(),
            label_key: label.as_ref().map(|attribute| attribute.value.to_owned()),
            actions,
        },
        evidence.map(|bytes| MapSites {
            node: node.position(),
            name: name.site(bytes),
            label: label.map(|attribute| attribute.site(bytes)),
            actions: action_sites,
        }),
    ))
}

fn read_action(
    node: SourceElement<'_>,
    evidence: Option<&[u8]>,
) -> Option<(Action, Option<ActionSites>)> {
    let name = text(node, "name")?;
    let mode = text(node, "activationMode");
    let label = text(node, "UILabel");
    let description = authored_text(node, "UIDescription");
    let (bindings, binding_sites) = read_bindings(node, mode.as_ref(), evidence);
    Some((
        Action {
            name: name.value.to_owned(),
            label_key: label.as_ref().map(|attribute| attribute.value.to_owned()),
            ui_description: description
                .as_ref()
                .map(|attribute| attribute.value.to_owned()),
            activation_mode: mode.as_ref().map(|attribute| attribute.value.to_owned()),
            bindings,
        },
        evidence.map(|bytes| ActionSites {
            node: node.position(),
            name: name.site(bytes),
            label: label.map(|attribute| attribute.site(bytes)),
            ui_description: description.map(|attribute| attribute.site(bytes)),
            mode: mode.map(|attribute| attribute.site(bytes)),
            bindings: binding_sites,
        }),
    ))
}

fn read_bindings(
    node: SourceElement<'_>,
    mode: Option<&Attribute<'_>>,
    evidence: Option<&[u8]>,
) -> (Vec<Binding>, Vec<BindingSites>) {
    let (mut bindings, mut binding_sites) = (Vec::new(), Vec::new());
    for device in Device::ALL {
        let mut push = |input: Attribute<'_>,
                        element: Option<SourceElement<'_>>,
                        mode: Option<&Attribute<'_>>,
                        inherited| {
            let binding = Binding {
                device,
                input: input.value.to_owned(),
                activation_mode: mode.map(|mode| mode.value.to_owned()),
            };
            if !bindings.contains(&binding) {
                bindings.push(binding);
                binding_sites.extend(evidence.map(|bytes| BindingSites {
                    input: input.site(bytes),
                    device: element.map_or(DeviceSite::Attribute, |item| {
                        DeviceSite::Element(item.position())
                    }),
                    mode: mode.map(|mode| mode.site(bytes)),
                    inherited,
                }));
            }
        };
        if let Some(input) = text(node, device.name()) {
            push(input, None, mode, false);
        }
        for element in named(node, device.name()) {
            let override_mode = text(element, "activationMode");
            let chosen_mode = override_mode.as_ref().or(mode);
            if let Some(input) = text(element, "input") {
                push(input, Some(element), chosen_mode, override_mode.is_none());
            }
            for data in named(element, "inputdata") {
                if let Some(input) = text(data, "input") {
                    push(input, Some(element), chosen_mode, override_mode.is_none());
                }
            }
        }
    }
    (bindings, binding_sites)
}
