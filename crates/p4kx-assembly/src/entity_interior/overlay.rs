// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::Transform;

use super::placement::{ContainerPlacement, basis, same_frame};
use crate::{Interior, InteriorPart, InteriorPartKind, ObjectContainerRef, Part, Placement};

fn light_base(path: &str) -> Option<&str> {
    let (stem, _) = path.rsplit_once('.')?;
    let (base, suffix) = stem.rsplit_once('_')?;
    suffix.eq_ignore_ascii_case("lights").then_some(base)
}

fn has_instrument(parts: &[Part], owner: usize, overlay: &InteriorPart) -> bool {
    let Some(base) = overlay.model_path().and_then(light_base) else {
        return false;
    };
    let mut matching = parts.iter().filter(|part| {
        part.parent() == Some(owner)
            && matches!(part.placement(), Placement::Helper(_) | Placement::PortNode)
            && part
                .geometry()
                .and_then(|path| path.rsplit_once('.'))
                .is_some_and(|(path, _)| path.eq_ignore_ascii_case(base))
            && same_frame(part.local(), overlay.local())
    });
    matching.next().is_some_and(|part| part.model().is_some()) && matching.next().is_none()
}

fn translation_only(frame: &Transform) -> bool {
    same_frame(&basis(frame), &Transform::IDENTITY) && !same_frame(frame, &Transform::IDENTITY)
}

impl ContainerPlacement {
    /// Rebases light meshes authored directly in the frame of a mounted instrument.
    pub(super) fn align_overlays(
        &self,
        parts: &[Part],
        owner: usize,
        reference: &ObjectContainerRef,
        interior: &mut Interior,
    ) {
        if self.helper_node.is_none()
            || reference
                .position()
                .into_iter()
                .chain(reference.rotation())
                .any(|x| x != 0.0)
            || !translation_only(&self.transform)
        {
            return;
        }
        let Some(inverse) = self.transform.inverse() else {
            return;
        };
        for index in 0..interior.parts.len() {
            let (parents, remaining) = interior.parts.split_at_mut(index);
            let Some(overlay) = remaining.first_mut() else {
                break;
            };
            if overlay.kind() == InteriorPartKind::Model
                && overlay.model().is_some()
                && overlay
                    .parent()
                    .and_then(|i| parents.get(i))
                    .is_some_and(|stream| {
                        stream.kind() == InteriorPartKind::Stream
                            && stream.parent() == Some(0)
                            && stream.world().is_identity()
                    })
                && !same_frame(overlay.local(), &Transform::IDENTITY)
                && has_instrument(parts, owner, overlay)
            {
                overlay.local = inverse.then(&overlay.local);
                overlay.world = overlay.local;
            }
        }
    }
}
