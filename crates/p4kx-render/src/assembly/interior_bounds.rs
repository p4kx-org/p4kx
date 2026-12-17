// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::borrow::Cow;

use super::{AssemblyScene, Bounds, Group, MAX_VIEW_ITEMS, Rows};
use crate::scene::apply;

fn contains(hull: Bounds, part: Bounds) -> bool {
    hull.min.into_iter().zip(part.min).all(|(a, b)| a <= b)
        && hull.max.into_iter().zip(part.max).all(|(a, b)| a >= b)
}

fn intersects(hull: Bounds, part: Bounds) -> bool {
    hull.min.into_iter().zip(part.max).all(|(a, b)| a <= b)
        && hull.max.into_iter().zip(part.min).all(|(a, b)| a >= b)
}

pub(super) struct InteriorBounds {
    hull: Option<Bounds>,
    visible: Bounds,
}

impl InteriorBounds {
    pub(super) fn new(hull: Option<Bounds>, anchor: Option<[f32; 3]>, placed: Bounds) -> Self {
        // A container explicitly anchored outside the hull may extend the assembly.
        let hull = hull.filter(|h| {
            h.is_valid()
                && !contains(*h, placed)
                && anchor.is_some_and(|point| {
                    contains(
                        *h,
                        Bounds {
                            min: point,
                            max: point,
                        },
                    )
                })
        });
        Self {
            hull,
            visible: if hull.is_some() {
                Bounds::EMPTY
            } else {
                placed
            },
        }
    }

    pub(super) const fn visible(&self) -> Bounds {
        self.visible
    }

    /// Retains only indexed geometry connected to the hull along every axis.
    pub(super) fn groups<'a>(
        &mut self,
        scene: &AssemblyScene,
        world: &Rows,
        source: &'a Group,
    ) -> Cow<'a, [Group]> {
        let whole = Cow::Borrowed(std::slice::from_ref(source));
        let Some(hull) = self.hull else {
            return whole;
        };
        let start = source.first_index as usize;
        let end = start.saturating_add(source.index_count as usize);
        let indices = scene.indices.get(start..end).unwrap_or_default();
        let triangles = indices.as_chunks::<3>().0.iter().map(|indices| {
            let mut bounds = Bounds::EMPTY;
            for &index in indices {
                if let Some(&[x, y, z, ..]) = scene.vertices.get(index as usize) {
                    bounds.include(apply(world, [x, y, z]));
                }
            }
            bounds
        });
        let mut placed = Bounds::EMPTY;
        let mut reach = hull;
        for triangle in triangles.clone() {
            placed.union(&triangle);
            extend_crossings(&mut reach, triangle);
        }
        if !intersects(hull, placed) {
            return Cow::Borrowed(&[]);
        }
        if contains(reach, placed) {
            self.visible.union(&placed);
            return whole;
        }
        Cow::Owned(spans(triangles, reach, *source, &mut self.visible))
    }
}

// A triangle crossing a hull plane rules out a gap there for this material range.
fn extend_crossings(reach: &mut Bounds, triangle: Bounds) {
    for ((lo, hi), (min, max)) in reach
        .min
        .iter_mut()
        .zip(&mut reach.max)
        .zip(triangle.min.into_iter().zip(triangle.max))
    {
        if min <= *lo && max >= *lo {
            *lo = f32::MIN;
        }
        if min <= *hi && max >= *hi {
            *hi = f32::MAX;
        }
    }
}

fn spans(
    triangles: impl Iterator<Item = Bounds>,
    reach: Bounds,
    source: Group,
    visible: &mut Bounds,
) -> Vec<Group> {
    let mut groups = Vec::new();
    let mut current = Group {
        index_count: 0,
        ..source
    };
    for triangle in triangles {
        if intersects(reach, triangle) {
            visible.union(&triangle);
            current.index_count += 3;
        } else {
            if current.index_count > 0 {
                groups.push(current);
                if groups.len() > MAX_VIEW_ITEMS {
                    return groups;
                }
            }
            current.first_index += current.index_count + 3;
            current.index_count = 0;
        }
    }
    if current.index_count > 0 {
        groups.push(current);
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly::SurfacePass;

    const HULL: Bounds = Bounds {
        min: [-3.0, -4.0, -1.0],
        max: [3.0, 4.0, 1.0],
    };

    #[test]
    fn exterior_anchors_can_carry_rooms_beside_the_hull() {
        let room = Bounds {
            min: [3.0, 5.0, 0.0],
            max: [4.0, 6.0, 1.0],
        };
        let outside = InteriorBounds::new(Some(HULL), Some([0.0, 6.0, 0.0]), room);
        assert_eq!(outside.visible(), room);
        let inside = InteriorBounds::new(Some(HULL), Some([0.0; 3]), room);
        assert!(!inside.visible().is_valid());
    }

    #[test]
    fn crossing_the_hull_preserves_the_overhang() {
        let mut reach = HULL;
        extend_crossings(
            &mut reach,
            Bounds {
                min: [2.0, 1.0, 0.0],
                max: [4.0, 2.0, 0.0],
            },
        );
        assert!(contains(
            reach,
            Bounds {
                min: [4.0, 1.0, 0.0],
                max: [6.0, 2.0, 0.0]
            }
        ));
        assert!(!intersects(
            reach,
            Bounds {
                min: [-7.0; 3],
                max: [-6.0; 3]
            }
        ));
    }

    #[test]
    fn a_gap_splits_draws_without_editing_the_shared_indices() {
        let source = Group {
            first_index: 18,
            index_count: 18,
            texture: Some(5),
            pass: SurfacePass::Opaque,
        };
        let near = Bounds {
            min: [0.0; 3],
            max: [1.0; 3],
        };
        let far = Bounds {
            min: [7.0; 3],
            max: [8.0; 3],
        };
        let mut visible = Bounds::EMPTY;
        let triangles = [far, near, near, far, near, far];
        let groups = spans(triangles.into_iter(), HULL, source, &mut visible);
        assert_eq!(
            groups,
            [
                Group {
                    first_index: 21,
                    index_count: 6,
                    ..source
                },
                Group {
                    first_index: 30,
                    index_count: 3,
                    ..source
                }
            ]
        );
        assert_eq!(visible, near);
    }
}
