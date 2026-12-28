// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;
use std::sync::Arc;

use p4kx_cryxml::Xml;

use crate::mtl_xml::XmlElement;
use crate::{Bone, BoneTransform};

/// Ordered directional joints bound to a skeleton and its registered AIM paths.
#[derive(Debug)]
pub struct AimDefinition {
    paths: Vec<String>,
    aim: u32,
    look: u32,
    pub(crate) joints: Arc<[Joint]>,
    pub(crate) positions: usize,
}

#[derive(Debug)]
pub(crate) struct Joint {
    pub(crate) controller: u32,
    pub(crate) base: BoneTransform,
    pub(crate) rotation: Mode,
    pub(crate) position: Option<(usize, Mode)>,
    pub(crate) skip_look: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Mode {
    Override,
    Additive,
}

impl Mode {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "Override" => Some(Self::Override),
            "Additive" => Some(Self::Additive),
            _ => None,
        }
    }
}

impl AimDefinition {
    /// Reads a registered directional joint list from text or binary CHRPARAMS.
    #[must_use]
    pub fn read(bytes: &[u8], bones: &[Bone]) -> Option<Self> {
        match p4kx_cryxml::read(bytes).ok()? {
            Xml::CryXml(doc) if !doc.is_lossy() => Self::bind(doc.root(), bones),
            Xml::CryXml(_) => None,
            Xml::Text(bytes) => {
                let text = str::from_utf8(bytes).ok()?;
                p4kx_cryxml::check_text_depth(text).ok()?;
                let doc = roxmltree::Document::parse(text).ok()?;
                Self::bind(doc.root_element(), bones)
            }
        }
    }

    fn bind<'a>(root: impl XmlElement<'a>, bones: &[Bone]) -> Option<Self> {
        let paths = registrations(child(root, "AnimationList")?);
        if paths.is_empty() {
            return None;
        }
        let ik = child(child(root, "IK_Definition")?, "DirectionalIK_Definition")?;
        let tokens = child(ik, "Tokens")?;
        let mut joints = Vec::new();
        let mut ids = HashSet::new();
        let mut positions = 0;
        for node in child(ik, "JointList")?
            .children()
            .filter(|n| n.name() == "Joint")
        {
            let name = node.attribute("JointName")?;
            let bone = bones.iter().find(|bone| bone.name == name)?;
            if joints.len() >= u128::BITS as usize || !ids.insert(bone.controller_id) {
                return None;
            }
            let position = match node.attribute("Position")? {
                "Excluded" => None,
                mode => {
                    positions += 1;
                    Some((positions - 1, Mode::parse(mode)?))
                }
            };
            joints.push(Joint {
                controller: bone.controller_id,
                base: bone.relative,
                rotation: Mode::parse(node.attribute("Rotation")?)?,
                position,
                skip_look: node.attribute("SkipInLookpose") == Some("1"),
            });
        }
        if joints.is_empty() {
            return None;
        }
        Some(Self {
            paths,
            aim: token(tokens.attribute("AimposeToken")?),
            look: token(tokens.attribute("LookposeToken")?),
            joints: joints.into(),
            positions,
        })
    }

    pub(crate) fn is_look(&self, path: &str, hash: u32) -> Option<bool> {
        let path = normalise(path);
        if !self
            .paths
            .iter()
            .any(|pattern| matches_path(pattern, &path))
        {
            return None;
        }
        (hash == self.aim || hash == self.look).then_some(hash == self.look)
    }
}

fn child<'a, E: XmlElement<'a>>(parent: E, name: &str) -> Option<E> {
    parent.children().find(|element| element.name() == name)
}

fn token(text: &str) -> u32 {
    crc32fast::hash(text.to_ascii_lowercase().as_bytes())
}

fn normalise(path: &str) -> String {
    path.trim_matches(['/', '\\'])
        .replace('\\', "/")
        .to_ascii_lowercase()
}

fn registrations<'a>(list: impl XmlElement<'a>) -> Vec<String> {
    let mut folder = String::new();
    let mut paths = Vec::new();
    for entry in list.children().filter(|n| n.name() == "Animation") {
        let Some(value) = entry.attribute("path") else {
            continue;
        };
        let path = normalise(value);
        if entry.attribute("name") == Some("#filepath") {
            folder = path;
        } else if path.rsplit_once('.').is_some_and(|(_, ext)| ext == "aim") && !folder.is_empty() {
            paths.push(format!("{folder}/{path}"));
        }
    }
    paths
}

fn matches_path(pattern: &str, path: &str) -> bool {
    if let Some(prefix) = pattern.strip_suffix("*/*.aim") {
        return path
            .strip_prefix(prefix)
            .is_some_and(|tail| tail.contains('/'));
    }
    if let Some(prefix) = pattern.strip_suffix("*.aim") {
        return path
            .strip_prefix(prefix)
            .is_some_and(|tail| !tail.contains('/'));
    }
    path == pattern
}
