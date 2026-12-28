// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

#[path = "aim_rig.rs"]
mod rig;
pub(crate) use rig::{Arm, Link, Reference, Rig};

use std::collections::HashSet;
use std::sync::Arc;

use p4kx_cryxml::Xml;

use crate::animation_path::{NamedClipSelector, Wildcard, archive_animation_path, directory_key};
use crate::mtl_xml::XmlElement;
use crate::{Bone, BoneTransform};

/// Ordered directional joints bound to a skeleton and its registered AIM paths.
#[derive(Debug)]
pub struct AimDefinition {
    paths: Vec<Registration>,
    aim: u32,
    look: u32,
    pub(crate) controllers: Arc<HashSet<u32>>,
    pub(crate) joints: Arc<[Joint]>,
    pub(crate) positions: usize,
    pub(crate) reference: Option<Arc<Reference>>,
    pub(crate) rig: Option<Arc<Rig>>,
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
        let paths: Vec<_> = root
            .children()
            .filter(|node| node.name().eq_ignore_ascii_case("AnimationList"))
            .flat_map(registrations)
            .collect();
        if paths.is_empty() {
            return None;
        }
        let setup = child(root, "IK_Definition")?;
        let ik = child(setup, "DirectionalIK_Definition")?;
        let tokens = child(ik, "Tokens")?;
        let mut joints = Vec::new();
        let mut ids = HashSet::new();
        let mut positions = 0;
        for node in child(ik, "JointList")?
            .children()
            .filter(|n| n.name() == "Joint")
        {
            let name = node.attribute("JointName")?;
            let bone = unique_bone(bones, name)?;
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
        let reference = Reference::read(ik, bones, &joints).map(Arc::new);
        let rig = reference
            .as_ref()
            .and_then(|r| Rig::read(setup, ik, bones, &joints, &r.parameter))
            .map(Arc::new);
        Some(Self {
            reference,
            rig,
            paths,
            aim: token(tokens.attribute("AimposeToken")?),
            look: token(tokens.attribute("LookposeToken")?),
            controllers: Arc::new(bones.iter().map(|bone| bone.controller_id).collect()),
            joints: joints.into(),
            positions,
        })
    }

    pub(crate) fn is_look(&self, path: &str, hash: u32) -> Option<bool> {
        let path = archive_animation_path(path)?;
        let stem = path.rsplit('/').next()?.rsplit_once('.')?.0;
        let folder = directory_key(path.clone());
        if !self
            .paths
            .iter()
            .any(|rule| rule.matches(&path, &folder, stem))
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

fn unique_bone<'a>(bones: &'a [Bone], name: &str) -> Option<&'a Bone> {
    let bone = bones.iter().find(|bone| bone.name == name)?;
    let ambiguous = bones.iter().any(|other| {
        !std::ptr::eq(bone, other)
            && (other.name == name || other.controller_id == bone.controller_id)
    });
    (!ambiguous).then_some(bone)
}

#[derive(Debug)]
enum Registration {
    Named(String),
    Pattern(Wildcard),
}

impl Registration {
    fn matches(&self, path: &str, folder: &str, stem: &str) -> bool {
        match self {
            Self::Named(target) => path.eq_ignore_ascii_case(target),
            Self::Pattern(pattern) => {
                pattern.includes_folder(folder) && pattern.capture(stem).is_some()
            }
        }
    }

    fn from_entry(name: &str, path: &str, scope: Option<&str>) -> Option<Self> {
        if !path.rsplit_once('.')?.1.eq_ignore_ascii_case("aim") {
            return None;
        }
        if let Some(named) = NamedClipSelector::loose(name, path) {
            return named.archive_path(scope).map(Self::Named);
        }
        let (pattern, _) = Wildcard::parse(name, path, scope).ok()?;
        Some(Self::Pattern(pattern))
    }
}

fn registrations<'a>(list: impl XmlElement<'a>) -> Vec<Registration> {
    let mut folder = None;
    let mut paths = Vec::new();
    for entry in list
        .children()
        .filter(|n| n.name().eq_ignore_ascii_case("Animation"))
    {
        let mut name = None;
        let mut path = None;
        let mut duplicate = false;
        let mut directive = false;
        for (key, value) in entry.attributes() {
            if key.eq_ignore_ascii_case("name") {
                directive |= value.eq_ignore_ascii_case("#filepath");
                duplicate |= name.replace(value).is_some();
            } else if key.eq_ignore_ascii_case("path") {
                duplicate |= path.replace(value).is_some();
            }
        }
        if directive {
            folder = path.filter(|value| !duplicate && !value.is_empty());
        } else if !duplicate
            && let (Some(name), Some(path)) = (name, path)
            && let Some(rule) = Registration::from_entry(name, path, folder)
        {
            paths.push(rule);
        }
    }
    paths
}
