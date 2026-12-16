# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Samples mapped colours at mesh face centres for the solid viewport."""

from __future__ import annotations

import itertools
from array import array
from collections.abc import Callable, Iterable, Sequence
from dataclasses import dataclass
from math import isfinite
from typing import TYPE_CHECKING

from .image_pixels import rgba_pixels
from .material_model import WHITE, Colour, TextureSlot
from .material_surface import DEFAULT_DETAIL_STRENGTH, metal_share, multiply

if TYPE_CHECKING:
    import bpy
    ImageLookup = Callable[[str], bpy.types.Image | None]

UV = tuple[float, float]
Coordinates = Sequence[UV | None]
_MAX_SAMPLES = 64


def _linear(value: float) -> float:
    """Decodes a normalized sRGB channel using IEC 61966-2-1."""
    return value / 12.92 if value <= 0.04045 else ((value + 0.055) / 1.055) ** 2.4


def _pixel(slot: TextureSlot, uv: UV, repeat: float, width: int, height: int) -> int | None:
    u, v = (coord * scale * repeat + offset for coord, scale, offset in zip(uv, slot.tiling, slot.offset))
    if not isfinite(u) or not isfinite(v):
        return None
    x = int((u % 1) * width) % width
    y = int((v % 1) * height) % height
    return 4 * (y * width + x)


def _samples(
    slot: TextureSlot | None, factor: Colour, uvs: Coordinates, repeat: float, lookup: ImageLookup,
    cutoff: float = 0.0,
) -> Iterable[Colour | None] | None:
    if slot is None:
        return itertools.repeat(factor, len(uvs))
    image = lookup(slot.texture) if slot.texture else None
    if image is None:
        return None
    pixels = rgba_pixels(image)
    if pixels is None:
        return None
    width, height = image.size
    srgb = not image.is_float and image.colorspace_settings.name == "sRGB"
    colours = []
    for uv in uvs:
        if uv is None:
            return None
        start = _pixel(slot, uv, repeat, width, height)
        if start is None:
            return None
        if pixels[start + 3] < cutoff:
            colours.append(None)
            continue
        rgb = pixels[start:start + 3]
        if not all(0 <= value <= 1 for value in rgb):
            return None
        colours.append(multiply(factor, tuple(_linear(c) if srgb else c for c in rgb)))
    return colours


def _detail(channel: float, red: float, strength: float) -> float:
    """Matches the surface graph's overlay of the red detail channel."""
    overlay = 2 * channel * red if channel < 0.5 else 1 - 2 * (1 - channel) * (1 - red)
    return channel + (overlay - channel) * strength


@dataclass(frozen=True, slots=True)
class BaseCoat:
    """Linear diffuse and reflection inputs before vertex wear."""

    tint: Colour
    diffuse: TextureSlot | None
    specular: Colour
    reflection: TextureSlot | None
    repeat: float
    macro: TextureSlot | None = None
    macro_repeat: float = 1.0
    detail: TextureSlot | None = None
    cutoff: float = 0.0
    weight: float = 1.0
    detail_strength: float = DEFAULT_DETAIL_STRENGTH

    @property
    def needs_uv(self) -> bool:
        """Checks whether any texture contributes to the sampled finish."""
        return any((self.diffuse, self.reflection, self.macro, self.detail))

    def samples(self, uvs: Coordinates, lookup: ImageLookup) -> list[Colour | None] | None:
        """Combines albedo, detail and reflectance in linear light at matching UVs."""
        if not uvs:
            return None
        base = _samples(self.diffuse, self.tint, uvs, self.repeat, lookup, self.cutoff)
        details = _samples(self.detail, WHITE, uvs, self.repeat, lookup)
        reflection = _samples(self.reflection, self.specular, uvs, self.repeat, lookup)
        shade = _samples(self.macro, WHITE, uvs, self.macro_repeat, lookup)
        if base is None or reflection is None or shade is None or details is None:
            return None
        colours = []
        for diffuse, specular, occlusion, detail in zip(base, reflection, shade, details):
            if diffuse is None:
                colours.append(None)
                continue
            if self.detail:
                diffuse = tuple(_detail(c, detail[0], self.detail_strength) for c in diffuse)
            metal = metal_share(specular)
            colours.append(tuple(
                (a + (b - a) * metal) * scale * self.weight
                for a, b, scale in zip(diffuse, specular, occlusion)
            ))
        return colours

    def average(self, uvs: Coordinates, lookup: ImageLookup) -> Colour | None:
        """Averages the covered samples of this coat."""
        visible = [rgb for rgb in self.samples(uvs, lookup) or () if rgb is not None]
        if not visible:
            return None
        return tuple(sum(values) / len(visible) for values in zip(*visible))


@dataclass(frozen=True, slots=True)
class VertexWear:
    """A constant or mapped base blended with wear by inverse vertex red."""

    base: Colour | BaseCoat
    layer: BaseCoat | None
    strength: float
    fallback: BaseCoat | None = None

    @property
    def needs_uv(self) -> bool:
        """Checks whether a coat can read a texture while resolving wear."""
        return any(isinstance(coat, BaseCoat) and coat.needs_uv for coat in (self.base, self.layer, self.fallback))

    def colour(self, uvs: Coordinates, red: list[float], lookup: ImageLookup) -> Colour | None:
        """Blends the layers at each face centre using the shader's coverage."""
        if self.strength and (not red or len(red) != len(uvs)):
            return self.fallback.average(uvs, lookup) if self.fallback else None
        weights = [max(0.0, min(1.0, (1.0 - value) * self.strength)) for value in red]
        if not any(weights):
            return self.base.average(uvs, lookup) if isinstance(self.base, BaseCoat) else self.base
        if self.layer is None:
            return None
        worn = self.layer.samples(uvs, lookup)
        if worn is None or any(rgb is None for rgb in worn):
            return None
        total = [0.0, 0.0, 0.0]
        base = self.base.samples(uvs, lookup) if isinstance(self.base, BaseCoat) else itertools.repeat(self.base)
        if base is None:
            return None
        for primary, colour, weight in zip(base, worn, weights):
            if primary is None:
                return None
            for i, (a, b) in enumerate(zip(primary, colour)):
                total[i] += a + weight * (b - a)
        return tuple(v / len(uvs) for v in total)


def _face_centres(mesh: bpy.types.Mesh, wanted: set[int]) -> Iterable[tuple[int, UV | None, bpy.types.MeshPolygon]]:
    layer = mesh.uv_layers.active
    slots = array("i", [0]) * len(mesh.polygons)
    mesh.polygons.foreach_get("material_index", slots)
    faces = {slot: array("I") for slot in wanted}
    for index, slot in enumerate(slots):
        if slot in faces:
            faces[slot].append(index)
    for slot, indices in faces.items():
        count = min(len(indices), _MAX_SAMPLES)
        for i in range(count):
            face = mesh.polygons[indices[(2 * i + 1) * len(indices) // (2 * count)]]
            centre = None
            if layer:
                coords = [layer.data[loop].uv for loop in face.loop_indices]
                centre = tuple(sum(axis) / len(coords) for axis in zip(*coords))
            yield slot, centre, face


def fill_viewport_colours(
    objects: Iterable[bpy.types.Object],
    coats: dict[bpy.types.Material, BaseCoat | VertexWear],
    lookup: ImageLookup,
) -> None:
    """Averages a bounded sample of face centres per slot without mixing neighbouring atlas regions."""
    if not coats:
        return
    samples: dict[bpy.types.Material, list[UV | None]] = {}
    red: dict[bpy.types.Material, list[float]] = {}
    for obj in objects:
        if obj.type != "MESH":
            continue
        mesh = obj.data
        wanted = {
            i for i, material in enumerate(mesh.materials)
            if material in coats and (mesh.uv_layers.active or not coats[material].needs_uv)
        }
        if not wanted:
            continue
        for slot, uv, face in _face_centres(mesh, wanted):
            material = mesh.materials[slot]
            coat = coats[material]
            if coat.needs_uv and (uv is None or not all(map(isfinite, uv))):
                continue
            samples.setdefault(material, []).append(uv)
            if isinstance(coat, VertexWear) and coat.strength:
                attr = mesh.color_attributes.active_color
                if attr and attr.domain in {"POINT", "CORNER"}:
                    indices = face.vertices if attr.domain == "POINT" else face.loop_indices
                    mean = sum(attr.data[i].color[0] for i in indices) / len(indices)
                    red.setdefault(material, []).append(mean)
    for material, uvs in samples.items():
        coat = coats[material]
        if isinstance(coat, VertexWear):
            rgb = coat.colour(uvs, red.get(material, []), lookup)
        else:
            rgb = coat.average(uvs, lookup)
        if rgb is not None and all(0 <= value <= 1 for value in rgb):
            material.diffuse_color = (*rgb, 1.0)
