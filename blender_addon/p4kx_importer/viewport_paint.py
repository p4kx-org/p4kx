# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Resolves material colours for the solid viewport without changing shader inputs."""

from __future__ import annotations

from array import array
from collections.abc import Iterable
from dataclasses import dataclass
from math import isclose, isfinite
from typing import TYPE_CHECKING

from .glb_material_slots import ViewportFactor
from .graph_spec import GraphSpec
from .material_coverage import primary_cutout
from .material_layers import WEIGHT_EPSILON
from .material_model import WHITE, MaterialDesc
from .material_surface import (
    GLTF_COLOUR_ATTRIBUTE, PER_VERTEX_TINT, BuildContext, reads_vertex_colours, signal_only_monitor,
)
from .viewport_colour import (
    base_coat, masked_primary, metal_cutout, metal_wear, palette_paint, rgb_primary, single_tile_paint,
)
from .viewport_rgb_mask import rgb_mask_paint
from .viewport_cache import sampled_colour
from .viewport_samples import BaseCoat, VertexWear
from .viewport_solid import accepts_solid_colour
from .viewport_weathering import vertex_wear, weathered_paint

if TYPE_CHECKING:
    import bpy


@dataclass(frozen=True, slots=True)
class TintedGlass:
    """A transparent surface with linear vertex tint and optional film coverage."""

    factor: ViewportFactor
    film: bool


def _needs_colour(
    material: bpy.types.Material, desc: MaterialDesc, spec: GraphSpec, factor: ViewportFactor,
) -> bool:
    current = tuple(material.diffuse_color)
    default = material.bl_rna.properties["diffuse_color"].default_array
    if current == tuple(default):
        return True
    return (
        factor.colour == WHITE and current == (*WHITE, 1.0)
        and (factor.alpha_mode == "opaque" or factor.uv_cutoff is not None)
        and (spec.linked("bsdf", "Base Color") is not None or signal_only_monitor(desc))
    )


def _mask_colour(desc: MaterialDesc, context: BuildContext, spec: GraphSpec, factor: ViewportFactor) -> bool:
    if primary_cutout(desc, context) or masked_primary(desc, context, spec, factor.colour):
        return True
    if (
        desc.shader.casefold() != "hardsurface" or desc.opacity != 1 or not 0 < desc.alpha_test <= 1
        or factor.colour == WHITE or desc.stencil or "STENCIL_MAP" in desc.gen_mask
        or not reads_vertex_colours(desc) or desc.slot("mask") or desc.slot("blend")
    ):
        return False
    if spec.linked("bsdf", "Alpha"):
        macro = desc.slot("diffuse")
        return (
            "MACRO_AO_MAP" in desc.gen_mask and macro is not None
            and context.texture_alpha.get(macro.texture) == "opacity"
        )
    # Active wear has a combined GLB colour but no single layer can supply its coverage.
    shares = desc.layer_shares
    wear = desc.number("WearBlendBase")
    if (
        not shares or len(shares) != 2 or not wear or not 0 < wear < 1
        or not isclose(shares[1], wear, abs_tol=WEIGHT_EPSILON)
        or not isclose(sum(shares), 1.0, abs_tol=WEIGHT_EPSILON)
        or not {"WEAR_LAYER", "USE_SPECULAR_MAPS"} <= desc.gen_mask or desc.textures
        or tuple(layer.name.casefold() for layer in desc.layers) != ("primary", "wear")
    ):
        return False
    for layer in desc.layers:
        source = context.materials.get(layer.material)
        if not source or source.shader.casefold() != "layer" or not context.usable(source).slot("diffuse"):
            return False
    tile = context.materials[desc.layers[0].material].slot("diffuse")
    return context.texture_alpha.get(tile.texture) == "opacity"


def _matches_factor(material: bpy.types.Material, factor: ViewportFactor) -> bool:
    """Compares the imported swatch at Blender's single precision."""
    return array("f", material.diffuse_color) == array("f", (*factor.colour, factor.alpha))


def viewport_paint(
    material: bpy.types.Material, desc: MaterialDesc, context: BuildContext, spec: GraphSpec,
    factor: ViewportFactor,
) -> BaseCoat | VertexWear | TintedGlass | None:
    """Applies constant colours and returns finishes that need mesh samples."""
    paint = None
    # Without vertex attributes only white multipliers and verified tiles drive native sampling.
    if factor.solid_colour is None or factor.colour == WHITE:
        paint = _resolve_paint(material, desc, context, spec, factor)
    if (
        paint is None and factor.solid_colour is not None and _matches_factor(material, factor)
        and accepts_solid_colour(desc, context, spec)
    ):
        material.diffuse_color = (*factor.solid_colour, 1.0)
    # Blender fills missing UVs with the texture origin when another primitive supplies a UV layer.
    if not factor.complete_uv and isinstance(paint, (BaseCoat, VertexWear)) and paint.needs_uv:
        material.diffuse_color = (*factor.colour, factor.alpha)
        return None
    return paint


def _resolve_paint(
    material: bpy.types.Material, desc: MaterialDesc, context: BuildContext, spec: GraphSpec,
    factor: ViewportFactor,
) -> BaseCoat | VertexWear | TintedGlass | None:
    """Matches the shader and current swatch to the indexed package finish."""
    if factor.verified_tile:
        if not _matches_factor(material, factor):
            return None
        if factor.uv_cutoff is not None:
            return rgb_mask_paint(desc, context, spec, factor)
        if factor.alpha_mode != "opaque" or factor.alpha != 1.0:
            return None
        return single_tile_paint(desc, context, spec, factor.colour)
    default = _needs_colour(material, desc, spec, factor)
    if (
        factor.alpha_mode == desc.alpha_mode == "opaque" and factor.alpha == 1.0 and factor.uv_cutoff is None
        and len(desc.layers) == 2 and spec.family == "surface" and spec.alpha_mode == "opaque"
        and (default or _matches_factor(material, factor))
    ):
        if mapped := weathered_paint(desc, context, spec, factor.colour):
            return mapped
        if (
            not default and "MACRO_NORMAL_MAP" not in desc.gen_mask
            and "PARALLAX_OCCLUSION_MAPPING" in desc.gen_mask
        ):
            return palette_paint(desc, context, spec, factor.colour)
    if (
        factor.alpha_mode == desc.alpha_mode == "mask" and factor.colour == WHITE and factor.alpha == 1
        and (default or tuple(material.diffuse_color) == (*WHITE, 1.0))
    ):
        if coat := rgb_primary(desc, context, spec, factor.uv_cutoff):
            return coat
    if not default or factor.alpha_mode != desc.alpha_mode:
        return None
    if factor.uv_cutoff is not None:
        return metal_cutout(desc, context, spec, factor.uv_cutoff)
    if spec.family == "glass":
        if (
            spec.alpha_mode == "blend" and factor.alpha_mode in {"blend", "mask"}
            and reads_vertex_colours(desc) and PER_VERTEX_TINT in desc.gen_mask
            and spec.linked("bsdf", "Base Color")
        ):
            return TintedGlass(factor, spec.linked("bsdf", "Alpha") is not None)
        return None
    if spec.family != "surface" or spec.alpha_mode != desc.alpha_mode:
        return None
    if factor.alpha_mode == "mask" and not _mask_colour(desc, context, spec, factor):
        return None
    if factor.alpha_mode == "blend" and (
        desc.shader.casefold() != "hardsurface" or not reads_vertex_colours(desc)
        or spec.linked("bsdf", "Alpha")
        or not isclose(spec.node("bsdf").inputs.get("Alpha", 1.0), factor.alpha, abs_tol=WEIGHT_EPSILON)
    ):
        return None
    colour = spec.node("bsdf").inputs.get("Base Color", factor.colour)
    if coat := palette_paint(desc, context, spec, factor.colour):
        material.diffuse_color = (*factor.colour, factor.alpha)
        return coat
    if spec.linked("bsdf", "Base Color") and (colour == WHITE or "MACRO_AO_MAP" in desc.gen_mask):
        if coat := base_coat(desc, context, factor.colour):
            if colour == WHITE or coat.weight < 1:
                return vertex_wear(desc, context, spec, coat)
        if colour == WHITE:
            return metal_wear(desc, context, spec)
    if colour != WHITE and all(0 <= channel <= 1 for channel in colour):
        material.diffuse_color = (*colour, factor.alpha)
    return None


def apply_sample(material, factor: ViewportFactor, paint, verified) -> bool:
    """Apply a verified sample only after the normal Solid precedence checks."""
    row = factor.sample
    if not row or paint is None:
        return False
    if isinstance(paint, TintedGlass):
        if "paint" not in row or row["paint"] is not None:
            return False
        red, green, blue, alpha = row["rgba"]
        colour = (red, green, blue, alpha if paint.film else factor.alpha)
    else:
        colour = sampled_colour(row, paint, verified)
        if colour is None:
            return False
    if not factor.verify_mesh or not factor.verify_mesh():
        return False
    material.diffuse_color = colour
    return True


def fill_glass_colours(
    objects: Iterable[bpy.types.Object], glass: dict[bpy.types.Material, TintedGlass],
) -> None:
    """Averages linear tint by local face area across each material's primitives."""
    if not glass:
        return
    totals = {material: [0.0] * 5 for material in glass}
    for obj in objects:
        if obj.type != "MESH":
            continue
        mesh = obj.data
        slots = {i: totals[m] for i, m in enumerate(mesh.materials) if m in glass}
        attribute = mesh.color_attributes.get(GLTF_COLOUR_ATTRIBUTE)
        if not slots or not attribute or attribute.domain not in {"POINT", "CORNER"}:
            continue
        for face in mesh.polygons:
            total = slots.get(face.material_index)
            if total is None:
                continue
            area = face.area
            if area <= 0 or not isfinite(area):
                continue
            indices = face.vertices if attribute.domain == "POINT" else face.loop_indices
            share = area / len(indices)
            for index in indices:
                for i, value in enumerate(attribute.data[index].color):
                    total[i] += value * share
            total[4] += area
    for material, (red, green, blue, alpha, area) in totals.items():
        if not area:
            continue
        tint = glass[material]
        rgb = tuple(c * v / area for c, v in zip(tint.factor.colour, (red, green, blue)))
        rgba = (*rgb, tint.factor.alpha * (alpha / area if tint.film else 1.0))
        if all(0 <= c <= 1 + WEIGHT_EPSILON for c in rgba):
            material.diffuse_color = tuple(min(c, 1.0) for c in rgba)
