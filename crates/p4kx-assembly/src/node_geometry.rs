// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::build;
use crate::geometry_choice::GeometryChoice;
use crate::node_body::is_head_type;
use crate::port::PortDefinition;
use crate::spec::EntitySpec;
use crate::{EntityNode, GeometryVariant, PortNode, VehicleImplementation};

/// Vehicle and container flags available when selecting a model at one port.
#[derive(Clone, Copy, Default)]
pub(crate) struct PortFlags<'a> {
    pub(crate) owner: &'a str,
    pub(crate) vehicle: Option<&'a VehicleImplementation>,
    shared: &'a [String],
}

impl<'a> PortFlags<'a> {
    /// A head shares the character's name with all its face parts.
    pub(crate) fn new(spec: &'a EntitySpec, vehicle: Option<&'a VehicleImplementation>) -> Self {
        let shared = if is_head_type(spec.classification.item_type_text()) {
            spec.port_flags.as_slice()
        } else {
            &[]
        };
        Self {
            owner: &spec.name,
            vehicle,
            shared,
        }
    }

    pub(crate) fn words<'p>(&'p self, node: &'p PortNode) -> Vec<&'p str> {
        flag_words(
            node.definition.as_deref(),
            self.vehicle,
            &node.name,
            self.shared,
        )
    }
}

/// A direct attachment of a distinct, more specific model from the same Record.
pub(crate) struct Refinement<'a> {
    pub(crate) record_index: u32,
    pub(crate) variant: &'a GeometryVariant,
}

/// Returns a variant that retains every parent tag and adds a tag from the child port.
pub(crate) fn refine<'a>(
    spec: &'a EntitySpec,
    parent: &GeometryVariant,
    definition: &PortDefinition,
) -> Option<Refinement<'a>> {
    let mut words = flag_words(Some(definition), None, "", &[]);
    if words.is_empty() {
        return None;
    }
    words.extend(parent.tags().iter().map(String::as_str));
    let variant = select_variant(&spec.variants, &words)?;
    let retains_parent = parent.tags().iter().all(|tag| {
        variant
            .tags()
            .iter()
            .any(|other| other.eq_ignore_ascii_case(tag))
    });
    if !retains_parent
        || distinct(variant.tags()) <= distinct(parent.tags())
        || build::file_key(variant.geometry().path()) == build::file_key(parent.geometry().path())
    {
        return None;
    }
    Some(Refinement {
        record_index: spec.record_index?,
        variant,
    })
}

/// Applies the selected model, keeping the main geometry as a fallback for a distinct path.
pub(crate) fn apply_variant(child: &mut EntityNode, variant: &GeometryVariant) {
    let mut tagged = variant.geometry().clone();
    child.choice = GeometryChoice::Flag;
    if let Some(main) = &child.geometry {
        if tagged.material.is_none() {
            tagged.inherit_material(main);
        }
        tagged.inherit_palette(Some(main));
        if tagged.path.eq_ignore_ascii_case(&main.path) {
            child.geometry = Some(tagged);
            return;
        }
    }
    child.fallback = child.geometry.replace(tagged);
}

/// Returns the variant whose tags are all among `words`, ignoring ASCII case; of several, the one
/// with the most distinct tags, the first on a tie. A variant without tags never matches.
pub(crate) fn select_variant<'v, W: AsRef<str>>(
    variants: &'v [GeometryVariant],
    words: &[W],
) -> Option<&'v GeometryVariant> {
    let mut best: Option<(&GeometryVariant, usize)> = None;
    for variant in variants {
        let tags = variant.tags();
        let covered = !tags.is_empty()
            && tags.iter().all(|tag| {
                words
                    .iter()
                    .any(|word| word.as_ref().eq_ignore_ascii_case(tag))
            });
        if !covered {
            continue;
        }
        let count = distinct(tags);
        if best.is_none_or(|(_, kept)| count > kept) {
            best = Some((variant, count));
        }
    }
    best.map(|(variant, _)| variant)
}

/// Returns how many tags there are, ignoring ASCII case and repeats.
fn distinct(tags: &[String]) -> usize {
    tags.iter()
        .enumerate()
        .filter(|(at, tag)| {
            !tags
                .iter()
                .take(*at)
                .any(|earlier| earlier.eq_ignore_ascii_case(tag))
        })
        .count()
}

/// Returns the words of the flags of the port `name` without a leading `$`: those of its
/// definition in the Entity Record, else those of the vehicle implementation's item port, then
/// the `shared` flags of the port container.
pub(crate) fn flag_words<'a>(
    definition: Option<&'a PortDefinition>,
    vehicle: Option<&'a VehicleImplementation>,
    name: &str,
    shared: &'a [String],
) -> Vec<&'a str> {
    let defined = definition.map_or_default(PortDefinition::flags);
    let flags = if defined.trim().is_empty() {
        vehicle
            .and_then(|vehicle| vehicle.item_port(name))
            .map_or_default(crate::VehicleItemPort::flags)
    } else {
        defined
    };
    port_words(flags, shared)
        .map(|word| word.trim_start_matches('$'))
        .filter(|word| !word.is_empty())
        .collect()
}

/// Returns the words of the port's own `flags`, then the `shared` flags of the port container:
/// the flags that choose a sub-geometry.
pub(crate) fn port_words<'a>(
    flags: &'a str,
    shared: &'a [String],
) -> impl Iterator<Item = &'a str> {
    flags
        .split_whitespace()
        .chain(shared.iter().map(String::as_str))
}

#[cfg(test)]
mod tests {
    use super::select_variant;
    use crate::{Geometry, GeometryVariant};

    fn variant(tags: &str, path: &str) -> GeometryVariant {
        GeometryVariant {
            tag_locations: Box::default(),
            tags: tags.split_whitespace().map(str::to_owned).collect(),
            geometry: Geometry::fixture(path),
        }
    }

    fn chosen<'v>(variants: &'v [GeometryVariant], words: &[&str]) -> Option<&'v str> {
        select_variant(variants, words).map(|variant| variant.geometry().path())
    }

    #[test]
    fn a_variant_needs_all_its_tags_among_the_words() {
        let variants = [variant("front left", "a"), variant("left", "b")];
        assert_eq!(chosen(&variants, &["left"]), Some("b"));
        assert_eq!(chosen(&variants, &["front"]), None);
    }

    #[test]
    fn the_variant_with_the_most_distinct_tags_wins_and_the_first_on_a_tie() {
        let variants = [
            variant("left", "one"),
            variant("center left", "two"),
            variant("right left", "three"),
        ];
        assert_eq!(chosen(&variants, &["left", "center", "right"]), Some("two"));
    }

    #[test]
    fn case_and_repeated_tags_do_not_count() {
        let variants = [variant("RIGHT", "single"), variant("Left left", "doubled")];
        assert_eq!(chosen(&variants, &["LEFT", "right"]), Some("single"));
    }

    #[test]
    fn a_variant_without_tags_never_matches() {
        let variants = [variant("", "untagged")];
        assert_eq!(chosen(&variants, &["left"]), None);
        assert_eq!(chosen(&variants, &[]), None);
    }

    #[test]
    fn a_paint_tag_matches_like_any_other() {
        let variants = [
            variant("Paint_Base_Red", "red"),
            variant("Paint_Base_Blue", "blue"),
        ];
        assert_eq!(chosen(&variants, &["Paint_Base_Blue"]), Some("blue"));
    }
}
