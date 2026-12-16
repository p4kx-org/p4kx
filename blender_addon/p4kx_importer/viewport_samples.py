# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Samples mapped colours at mesh face centres for the solid viewport."""

from __future__ import annotations

import itertools
from collections import defaultdict
from collections.abc import Callable, Iterable, Sequence
from dataclasses import dataclass, field
from math import isfinite
from typing import TYPE_CHECKING

from .image_pixels import rgba_pixels
from .material_model import WHITE, Colour, TextureSlot
from .material_surface import DEFAULT_DETAIL_STRENGTH, metal_share, multiply
from .viewport_faces import surface_samples

if TYPE_CHECKING:
    import bpy
    ImageLookup = Callable[[str], bpy.types.Image | None]

UV = tuple[float, float]
Coordinates = Sequence[UV | None]


def _weighted_mean(colours: Iterable[Colour | None], areas: Sequence[float] | None) -> Colour | None:
    total = [0.0, 0.0, 0.0]
    covered = 0.0
    for index, rgb in enumerate(colours):
        if rgb is None:
            continue
        area = areas[index] if areas is not None else 1.0
        covered += area
        for channel, value in enumerate(rgb):
            total[channel] += value * area
    if not covered:
        return None
    return tuple(value / covered for value in total)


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

    def average(
        self, uvs: Coordinates, lookup: ImageLookup, areas: Sequence[float] | None = None,
    ) -> Colour | None:
        """Averages the covered samples of this coat by represented area."""
        return _weighted_mean(self.samples(uvs, lookup) or (), areas)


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

    def colour(
        self, uvs: Coordinates, red: list[float], lookup: ImageLookup, areas: Sequence[float] | None = None,
    ) -> Colour | None:
        """Blends the layers at each face centre using the shader's coverage."""
        if self.strength and (not red or len(red) != len(uvs)):
            return self.fallback.average(uvs, lookup, areas) if self.fallback else None
        weights = [max(0.0, min(1.0, (1.0 - value) * self.strength)) for value in red]
        if not any(weights):
            return self.base.average(uvs, lookup, areas) if isinstance(self.base, BaseCoat) else self.base
        if self.layer is None:
            return None
        worn = self.layer.samples(uvs, lookup)
        if worn is None or any(rgb is None for rgb in worn):
            return None
        base = self.base.samples(uvs, lookup) if isinstance(self.base, BaseCoat) else [self.base] * len(uvs)
        if base is None or any(rgb is None for rgb in base):
            return None
        blended = (
            tuple(a + weight * (b - a) for a, b in zip(primary, colour))
            for primary, colour, weight in zip(base, worn, weights)
        )
        return _weighted_mean(blended, areas)


@dataclass(slots=True)
class _Samples:
    uvs: list[UV | None] = field(default_factory=list)
    areas: list[float] = field(default_factory=list)
    red: list[float] = field(default_factory=list)


def _centre(layer: bpy.types.MeshUVLoopLayer, face: bpy.types.MeshPolygon) -> UV:
    coords = [layer.data[loop].uv for loop in face.loop_indices]
    return tuple(sum(axis) / len(coords) for axis in zip(*coords))


def fill_viewport_colours(
    objects: Iterable[bpy.types.Object],
    coats: dict[bpy.types.Material, BaseCoat | VertexWear],
    lookup: ImageLookup,
) -> None:
    """Averages a bounded sample of face centres per slot without mixing neighbouring atlas regions."""
    if not coats:
        return
    samples: dict[bpy.types.Material, _Samples] = defaultdict(_Samples)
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
        for slot, face, area in surface_samples(mesh, wanted):
            material = mesh.materials[slot]
            coat = coats[material]
            uv = _centre(mesh.uv_layers.active, face) if coat.needs_uv else None
            if uv is not None and not all(map(isfinite, uv)):
                continue
            group = samples[material]
            group.uvs.append(uv)
            group.areas.append(area)
            if isinstance(coat, VertexWear) and coat.strength:
                attr = mesh.color_attributes.active_color
                if attr and attr.domain in {"POINT", "CORNER"}:
                    indices = face.vertices if attr.domain == "POINT" else face.loop_indices
                    mean = sum(attr.data[i].color[0] for i in indices) / len(indices)
                    if isfinite(mean):
                        group.red.append(mean)
    for material, group in samples.items():
        coat = coats[material]
        if isinstance(coat, VertexWear):
            rgb = coat.colour(group.uvs, group.red, lookup, group.areas)
        else:
            rgb = coat.average(group.uvs, lookup, group.areas)
        if rgb is not None and all(0 <= value <= 1 for value in rgb):
            material.diffuse_color = (*rgb, 1.0)
