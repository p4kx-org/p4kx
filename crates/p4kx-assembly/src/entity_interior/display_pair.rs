// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::Arc;

use p4kx_model::{Model, Transform};

mod extent;

use self::extent::Extent;
use super::placement::{ContainerPlacement, FRAME_EPSILON, basis, same_frame};
use crate::{Interior, InteriorPartKind, IssueKind};

impl ContainerPlacement {
    /// Places a detached relative display only when another mount proves the missing seat.
    pub(super) fn align_displays(&self, interior: &mut Interior) {
        if self.tile_owner.is_some()
            && let Some((index, frame)) = missing_partner(interior)
            && let Some(display) = interior.parts.get_mut(index)
        {
            display.local = frame;
            display.world = frame;
        }
    }
}

fn missing_partner(interior: &Interior) -> Option<(usize, Transform)> {
    let mut screens = interior
        .parts()
        .iter()
        .enumerate()
        .filter(|(_, part)| part.name().starts_with("ui_screen_"));
    let displays = [
        screens.next()?,
        screens.next()?,
        screens.next()?,
        screens.next()?,
    ];
    let (_, first) = displays[0];
    let parent = first.parent()?;
    let stream = interior.parts().get(parent)?;
    if screens.next().is_some()
        || first.name() != "ui_screen_16x9_a"
        || stream.kind() != InteriorPartKind::Stream
        || stream.parent() != Some(0)
        || !stream.world().is_identity()
        || interior.issues().iter().any(|issue| {
            matches!(
                issue.kind(),
                IssueKind::TooManyParts { .. }
                    | IssueKind::ObjectsLeftOut { .. }
                    | IssueKind::UnsupportedObjects { .. }
            )
        })
    {
        return None;
    }
    let model = first.model.as_ref()?;
    let lod = interior.lod();
    let (a, b) = mounts(interior, parent)?;
    let panels = displays.map(|(index, part)| {
        if part.parent() != first.parent()
            || part.kind() != InteriorPartKind::Model
            || part.model_path() != first.model_path()
            || !Arc::ptr_eq(part.model.as_ref()?, model)
            || !Arc::ptr_eq(&part.materials, &first.materials)
        {
            return None;
        }
        let frame = *part.local();
        Some(Panel {
            index,
            frame,
            extent: Extent::of(model, lod, &frame)?,
        })
    });
    let [first, second, third, fourth] = panels;
    let panels = [first?, second?, third?, fourth?];
    complete(&panels, &a, &b, model, lod).or_else(|| complete(&panels, &b, &a, model, lod))
}

fn mounts(interior: &Interior, stream: usize) -> Option<(Extent, Extent)> {
    let mut mounts = interior.parts().iter().filter(|part| {
        part.parent() == Some(stream) && part.name().starts_with("cor_ceiling_vent_monitor_")
    });
    let brackets = [mounts.next()?, mounts.next()?];
    if mounts.next().is_some()
        || !matches!(
            [brackets[0].name(), brackets[1].name()],
            ["cor_ceiling_vent_monitor_a", "cor_ceiling_vent_monitor_b"]
                | ["cor_ceiling_vent_monitor_b", "cor_ceiling_vent_monitor_a"]
        )
        || brackets
            .iter()
            .any(|part| part.kind() != InteriorPartKind::Model)
    {
        return None;
    }
    let lod = interior.lod();
    let [a, b] = brackets.map(|part| Extent::of(part.model()?, lod, part.local()));
    let (a, b) = (a?, b?);
    a.separate(&b).then_some((a, b))
}

struct Panel {
    index: usize,
    frame: Transform,
    extent: Extent,
}

fn complete(
    panels: &[Panel; 4],
    full: &Extent,
    partial: &Extent,
    model: &Model,
    lod: u32,
) -> Option<(usize, Transform)> {
    let mut paired = panels.iter().filter(|panel| full.contains(&panel.extent));
    let mut single = panels
        .iter()
        .filter(|panel| partial.contains(&panel.extent));
    let mut loose = panels
        .iter()
        .filter(|panel| full.separate(&panel.extent) && partial.separate(&panel.extent));
    let (left, right, lone, stray) = (
        paired.next()?,
        paired.next()?,
        single.next()?,
        loose.next()?,
    );
    if !left.extent.separate(&right.extent)
        || stray.extent.span() <= full.span().max(partial.span())
        || stray.extent.gap(partial).min(stray.extent.gap(full)) <= partial.gap(full)
    {
        return None;
    }
    let same = |other: &Panel| basis(&other.frame) == basis(&lone.frame);
    let (anchor, partner) = match (same(left), same(right)) {
        (true, false) => (left, right),
        (false, true) => (right, left),
        _ => return None,
    };
    // A detached screen still carries the half-turn in the frame of its partner.
    let relative = anchor.frame.inverse()?.then(&partner.frame);
    let turn = basis(&stray.frame);
    if !same_frame(&basis(&relative), &turn)
        || !same_frame(&turn.then(&turn), &Transform::IDENTITY)
        || (turn.rows[0][0] + 1.0).abs() > FRAME_EPSILON
    {
        return None;
    }
    let target = lone.frame.then(&relative).finite()?;
    let extent = Extent::of(model, lod, &target)?;
    (partial.contains(&extent) && extent.separate(&lone.extent)).then_some((stray.index, target))
}

#[cfg(test)]
mod tests;
