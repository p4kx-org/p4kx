// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_dataforge::StructValue;

use crate::flex::Flex;
use crate::reader::{child, flag, float, text};
use crate::style::{Behaviour, GeometryModifiers, Modifiers};
use crate::widget::Widget;

const MAX_SCALE: f32 = 1.0e4;
const MAX_SHARE: f32 = 1.0e4;
const MAX_STYLE: f32 = 1.0e6;
const MAX_TURN: f32 = 1.0e6;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Dim {
    Fixed(f32),
    Percent(f32),
    OfWidth(f32),
    OfHeight(f32),
    Auto,
}

impl Dim {
    pub(crate) fn parse(value: Option<&StructValue<'_>>) -> Self {
        let Some(value) = value else {
            return Self::Auto;
        };
        let amount = float(value, "value").unwrap_or(0.0);
        match text(value, "behavior") {
            Some("Percent") => Self::Percent(amount),
            Some("PercentOfX") => Self::OfWidth(amount),
            Some("PercentOfY") => Self::OfHeight(amount),
            Some("Auto") => Self::Auto,
            _ => Self::Fixed(amount),
        }
    }

    pub(crate) const fn with_amount(self, amount: f32) -> Self {
        match self {
            Self::Fixed(_) | Self::Auto => Self::Fixed(amount),
            Self::Percent(_) => Self::Percent(amount),
            Self::OfWidth(_) => Self::OfWidth(amount),
            Self::OfHeight(_) => Self::OfHeight(amount),
        }
    }

    pub(crate) const fn amount(self) -> f32 {
        match self {
            Self::Fixed(value)
            | Self::Percent(value)
            | Self::OfWidth(value)
            | Self::OfHeight(value) => value,
            Self::Auto => 0.0,
        }
    }

    pub(crate) const fn with_behaviour(behaviour: Behaviour, amount: f32) -> Self {
        match behaviour {
            Behaviour::Fixed => Self::Fixed(amount),
            Behaviour::Percent => Self::Percent(amount),
            Behaviour::OfWidth => Self::OfWidth(amount),
            Behaviour::OfHeight => Self::OfHeight(amount),
            Behaviour::Auto => Self::Auto,
        }
    }

    pub(crate) fn along(self, parent: f32, other: f32) -> Option<f32> {
        match self {
            Self::Fixed(value) => Some(value),
            Self::Percent(value) => Some(value * parent),
            Self::OfWidth(value) | Self::OfHeight(value) => Some(value * other),
            Self::Auto => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Edges {
    pub(crate) top: f32,
    pub(crate) right: f32,
    pub(crate) bottom: f32,
    pub(crate) left: f32,
}

impl Edges {
    pub(crate) fn parse(value: Option<&StructValue<'_>>) -> Self {
        let Some(value) = value else {
            return Self::default();
        };
        let edge = |name| float(value, name).unwrap_or(0.0);
        Self {
            top: edge("top"),
            right: edge("right"),
            bottom: edge("bottom"),
            left: edge("left"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Overflow {
    #[default]
    Visible,
    Clip,
    ClipFade,
    Fade,
}

impl Overflow {
    pub(crate) fn parse(structure: &StructValue<'_>) -> Self {
        match child(structure, "overflow").and_then(|overflow| text(overflow, "overflow")) {
            Some("Clip") => Self::Clip,
            Some("ClipFade") => Self::ClipFade,
            Some("Fade") => Self::Fade,
            _ => Self::Visible,
        }
    }

    pub(crate) const fn clips(self) -> bool {
        matches!(self, Self::Clip | Self::ClipFade)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Bounds {
    pub(crate) min: [Option<Dim>; 2],
    pub(crate) max: [Option<Dim>; 2],
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct AuthoredBounds {
    min: [Limit; 2],
    max: [Limit; 2],
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Limit {
    enabled: bool,
    dim: Option<Dim>,
}

impl AuthoredBounds {
    pub(crate) fn parse(sizing: Option<&StructValue<'_>>) -> Self {
        let Some(sizing) = sizing else {
            return Self::default();
        };
        let bound = |enable, name| Limit {
            enabled: flag(sizing, enable).unwrap_or(false),
            dim: child(sizing, name).map(|dim| Dim::parse(Some(dim))),
        };
        Self {
            min: [
                bound("enableMinWidth", "minWidth"),
                bound("enableMinHeight", "minHeight"),
            ],
            max: [
                bound("enableMaxWidth", "maxWidth"),
                bound("enableMaxHeight", "maxHeight"),
            ],
        }
    }
}

/// The geometry of a widget after the style cascade: sizes, offsets, spacing, the transform
/// parameters and the flex container.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Geometry {
    pub(crate) size: [Dim; 2],
    pub(crate) bounds: Bounds,
    pub(crate) offset: [f32; 2],
    pub(crate) padding: Edges,
    pub(crate) margin: Edges,
    pub(crate) pivot: [f32; 2],
    pub(crate) anchor: [f32; 2],
    pub(crate) rotation: [f32; 3],
    pub(crate) scale: [f32; 2],
    pub(crate) flex: Option<Flex>,
    pub(crate) grow: f32,
    pub(crate) shrink: f32,
    pub(crate) invalid: bool,
}

const fn finite_or(value: f32, fallback: f32, invalid: &mut bool) -> f32 {
    if value.is_finite() {
        value
    } else {
        *invalid = true;
        fallback
    }
}

/// Returns a number a style entry sets when it is finite, held to a sane range.
fn limited(value: Option<f32>) -> Option<f32> {
    value
        .filter(|value| value.is_finite())
        .map(|value| value.clamp(-MAX_STYLE, MAX_STYLE))
}

fn pick<const N: usize>(base: [f32; N], over: [Option<f32>; N]) -> [f32; N] {
    let mut out = base;
    for (slot, value) in out.iter_mut().zip(over) {
        if let Some(value) = limited(value) {
            *slot = value;
        }
    }
    out
}

fn styled(dim: Dim, amount: Option<f32>, behaviour: Option<Behaviour>) -> Dim {
    match (behaviour, amount) {
        (Some(behaviour), amount) => {
            Dim::with_behaviour(behaviour, amount.unwrap_or_else(|| dim.amount()))
        }
        (None, Some(amount)) => dim.with_amount(amount),
        (None, None) => dim,
    }
}

fn sized(base: [Dim; 2], over: &GeometryModifiers) -> [Dim; 2] {
    let mut out = base;
    for ((dim, amount), behaviour) in out.iter_mut().zip(over.size).zip(over.behaviour) {
        *dim = styled(*dim, limited(amount), behaviour);
    }
    out
}

fn bounded(
    base: [Limit; 2],
    over: [Option<f32>; 2],
    enabled: [Option<bool>; 2],
    behaviour: [Option<Behaviour>; 2],
) -> [Option<Dim>; 2] {
    let mut bounds = [None; 2];
    let axes = base.into_iter().zip(over).zip(enabled).zip(behaviour);
    for (slot, (((limit, value), switch), unit)) in bounds.iter_mut().zip(axes) {
        let amount = limited(value);
        let dim = limit.dim.unwrap_or(Dim::Auto);
        let active = limit.enabled || amount.is_some();
        // A disabled zero is a template placeholder unless a style supplies a value.
        if switch.unwrap_or(active) && (active || dim.amount() != 0.0) {
            *slot = Some(styled(dim, amount, unit));
        }
    }
    bounds
}

fn padded(base: Edges, [top, right, bottom, left]: [Option<f32>; 4]) -> Edges {
    Edges {
        top: limited(top).unwrap_or(base.top),
        right: limited(right).unwrap_or(base.right),
        bottom: limited(bottom).unwrap_or(base.bottom),
        left: limited(left).unwrap_or(base.left),
    }
}

fn sane<const N: usize>(
    values: [f32; N],
    fallback: f32,
    limit: f32,
    invalid: &mut bool,
) -> [f32; N] {
    values.map(|value| finite_or(value, fallback, invalid).clamp(-limit, limit))
}

impl Geometry {
    pub(crate) fn of(widget: &Widget, style: &Modifiers) -> Self {
        let (over, pose) = (&style.geometry, &widget.pose);
        let mut invalid = false;
        let position = pick(pose.position, over.position);
        let shift = pick(pose.position_offset, over.position_offset);
        let mut turn = pick(pose.orientation, over.orientation);
        let extra = pick(pose.orientation_offset, over.orientation_offset);
        for (angle, extra) in turn.iter_mut().zip(extra) {
            *angle += extra;
        }
        let [grow, shrink] = pick([widget.grow, widget.shrink], over.item);
        Self {
            grow,
            shrink,
            size: sized(widget.size, over),
            bounds: Bounds {
                min: bounded(
                    widget.bounds.min,
                    over.min,
                    over.min_enabled,
                    over.min_behaviour,
                ),
                max: bounded(
                    widget.bounds.max,
                    over.max,
                    over.max_enabled,
                    over.max_behaviour,
                ),
            },
            offset: [position[0] + shift[0], position[1] + shift[1]],
            padding: padded(widget.padding, over.padding),
            margin: padded(widget.margin, over.margin),
            pivot: sane(pick(pose.pivot, over.pivot), 0.0, MAX_SHARE, &mut invalid),
            anchor: sane(pick(pose.anchor, over.anchor), 0.0, MAX_SHARE, &mut invalid),
            rotation: sane(turn, 0.0, MAX_TURN, &mut invalid),
            scale: sane(pick(pose.scale, over.scale), 1.0, MAX_SCALE, &mut invalid),
            flex: widget.flex.map(|mut flex| {
                over.flex.apply(&mut flex);
                flex.apply_gaps(over.gap);
                flex
            }),
            invalid,
        }
    }
}
