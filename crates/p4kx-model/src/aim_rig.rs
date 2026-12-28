// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use super::{Joint, child, unique_bone};
use crate::mtl_xml::XmlElement;
use crate::{Bone, BoneTransform};

#[derive(Debug)]
pub(crate) struct Reference {
    pub(crate) start: Arc<[Link]>,
    pub(crate) parameter: Arc<[Link]>,
}

impl Reference {
    pub(super) fn read<'a>(
        directional: impl XmlElement<'a>,
        bones: &[Bone],
        joints: &[Joint],
    ) -> Option<Self> {
        let skeleton = Skeleton { bones, joints };
        let node = child(directional, "Joints")?;
        let from = node.attribute("StartJoint")?;
        let orient = node.attribute("ParameterJoint")?;
        let start = Arc::from(skeleton.path(from)?);
        let parameter = if from == orient {
            Arc::clone(&start)
        } else {
            Arc::from(skeleton.path(orient)?)
        };
        Some(Self { start, parameter })
    }
}

#[derive(Debug)]
pub(crate) struct Link {
    pub(crate) controller: u32,
    pub(crate) bind: BoneTransform,
    pub(crate) slot: Option<usize>,
}

#[derive(Debug)]
pub(crate) struct Arm {
    pub(crate) hand: Vec<Link>,
    pub(crate) target: Vec<Link>,
    pub(crate) weight: Link,
}

#[derive(Debug)]
pub(crate) struct Rig {
    pub(crate) sight: Arc<[Link]>,
    pub(crate) spine: Range<usize>,
    pub(crate) arms: Vec<Arm>,
}

struct Skeleton<'a> {
    bones: &'a [Bone],
    joints: &'a [Joint],
}

impl Skeleton<'_> {
    fn link(&self, bone: &Bone) -> Link {
        Link {
            controller: bone.controller_id,
            bind: bone.relative,
            slot: self
                .joints
                .iter()
                .position(|joint| joint.controller == bone.controller_id),
        }
    }

    fn path(&self, end: &str) -> Option<Vec<Link>> {
        let mut bone = unique_bone(self.bones, end)?;
        let mut chain = Vec::new();
        let mut ids = HashSet::new();
        loop {
            if !ids.insert(bone.controller_id) {
                return None;
            }
            chain.push(self.link(bone));
            let Some(parent) = bone.parent else { break };
            bone = unique_bone(self.bones, &self.bones.get(parent)?.name)?;
        }
        chain.reverse();
        Some(chain)
    }

    fn arm(&self, [root, end, target_name]: [&str; 3], weight: &str) -> Option<Arm> {
        let weight = self.link(unique_bone(self.bones, weight)?);
        self.joints.get(weight.slot?)?.position?;
        let target = self.path(target_name)?;
        self.joints.get(target.last()?.slot?)?.position?;
        let hand = self.path(end)?;
        let start = hand.len().checked_sub(4)?;
        if hand.get(start)?.controller != unique_bone(self.bones, root)?.controller_id
            || hand.get(start..)?.iter().any(|link| {
                link.slot.is_none()
                    || target
                        .iter()
                        .any(|other| other.controller == link.controller)
            })
        {
            return None;
        }
        Some(Arm {
            hand,
            target,
            weight,
        })
    }

    fn arms<'a, E: XmlElement<'a>>(&self, ik: E) -> Option<Vec<Arm>> {
        let limbs = child(ik, "LimbIK_Definition")?;
        let driven = child(ik, "Animation_Driven_IK_Targets")?;
        let mut weights = bindings(limbs, driven);
        let mut used = HashSet::new();
        Some(
            limbs
                .children()
                .filter(|node| node.name() == "IK" && node.attribute("Solver") == Some("IK1P"))
                .filter_map(|entry| {
                    let key = [
                        entry.attribute("Root")?,
                        entry.attribute("EndEffector")?,
                        entry.attribute("IKTarget")?,
                    ];
                    self.arm(key, weights.remove(&key)?)
                })
                .filter(|arm| {
                    arm.hand
                        .last()
                        .is_some_and(|joint| used.insert(joint.controller))
                })
                .take(2)
                .collect(),
        )
    }
}

fn bindings<'a, E: XmlElement<'a>>(limbs: E, driven: E) -> HashMap<[&'a str; 3], &'a str> {
    let solvers: HashMap<_, _> = limbs
        .children()
        .filter(|node| {
            node.name() == "IK"
                && node.attribute("Solver") == Some("3BAS")
                && node.attribute("EndEffectorChild").is_none()
        })
        .filter_map(|node| {
            Some((
                node.attribute("Handle")?,
                (node.attribute("Root")?, node.attribute("EndEffector")?),
            ))
        })
        .collect();
    driven
        .children()
        .filter(|node| node.name() == "ADIKTarget")
        .filter_map(|entry| {
            let &(root, end) = solvers.get(entry.attribute("Handle")?)?;
            Some((
                [root, end, entry.attribute("Target")?],
                entry.attribute("Weight")?,
            ))
        })
        .collect()
}

impl Rig {
    pub(super) fn read<'a, E: XmlElement<'a>>(
        ik: E,
        directional: E,
        bones: &[Bone],
        joints: &[Joint],
        sight: &Arc<[Link]>,
    ) -> Option<Self> {
        let setup = child(directional, "AimAdjust")?;
        let neck: usize = setup.attribute("ParaJointNeckLength")?.parse().ok()?;
        let length: usize = setup.attribute("SpineLength")?.parse().ok()?;
        let skeleton = Skeleton { bones, joints };
        // Walk from the parameter joint to the spine tip, then to its fixed anchor.
        let end = sight.len().checked_sub(neck)?;
        let start = end.checked_sub(length)?;
        let spine = start..end;
        if start == 0
            || length == 0
            || sight
                .get(spine.clone())?
                .iter()
                .any(|link| link.slot.is_none())
        {
            return None;
        }
        Some(Self {
            sight: Arc::clone(sight),
            spine,
            arms: skeleton.arms(ik).unwrap_or_default(),
        })
    }
}
