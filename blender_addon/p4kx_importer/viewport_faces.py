# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Selects representative mesh faces by local surface area for Solid view."""

from __future__ import annotations

from array import array
from bisect import bisect_right
from collections import Counter
from collections.abc import Iterator
from itertools import accumulate
from math import isfinite
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    import bpy


def _strata(samples: int) -> tuple[float, ...]:
    """Varies the position within each equal-area interval to avoid periodic face order."""
    offsets = (0.5,)
    while len(offsets) < samples:
        offsets = tuple((bit + value) / 2 for value in offsets for bit in (1, 0))
    return tuple((i + value) / samples for i, value in enumerate(offsets[:samples]))


_STRATA = _strata(128)


def _representatives(indices: array[int], areas: array[float]) -> Iterator[tuple[int, float]]:
    if len(indices) <= len(_STRATA):
        for index in indices:
            yield index, areas[index]
        return

    cumulative = array("d", accumulate(areas[i] for i in indices))
    total = cumulative[-1]
    weight = total / len(_STRATA)
    hits = Counter(bisect_right(cumulative, total * position) for position in _STRATA)
    for index, count in hits.items():
        yield indices[index], count * weight


def surface_samples(
    mesh: bpy.types.Mesh, wanted: set[int],
) -> Iterator[tuple[int, bpy.types.MeshPolygon, float]]:
    """Yields the slot, polygon and represented surface area of each selected face."""
    slots = array("i", [0]) * len(mesh.polygons)
    areas = array("f", [0.0]) * len(mesh.polygons)
    mesh.polygons.foreach_get("material_index", slots)
    mesh.polygons.foreach_get("area", areas)
    faces = {slot: array("I") for slot in wanted}
    for index, slot in enumerate(slots):
        if slot in faces and areas[index] > 0 and isfinite(areas[index]):
            faces[slot].append(index)
    for slot, indices in faces.items():
        for index, weight in _representatives(indices, areas):
            yield slot, mesh.polygons[index], weight
