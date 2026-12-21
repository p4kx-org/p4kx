# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Verifies GLB material ordinals and retains factors for the solid viewport."""

from array import array
from collections.abc import Callable, Iterable, Mapping
from dataclasses import dataclass, replace
from typing import Any

from .material_model import WHITE, Colour

INDEX_PROPERTY = "p4kx_index"


@dataclass(frozen=True, slots=True)
class TileTint:
    """Expected unmapped GLB factors for a material with a separate package image."""

    colour: Colour
    metallic: float
    uv_cutoff: float | None = None


@dataclass(frozen=True, slots=True)
class ViewportFactor:
    """Linear GLB colour and coverage for a slot with an explicit material ordinal."""

    colour: Colour
    alpha_mode: str
    alpha: float
    uv_cutoff: float | None = None
    verified_tile: bool = False
    complete_uv: bool = True
    solid_colour: Colour | None = None
    sample: dict | None = None
    verify_mesh: Callable[[], bool] | None = None


def bind_samples(colours, document, rows, bindings, verify_mesh):
    """Bind each candidate swatch to one tagged material and all its primitives."""
    if not isinstance(rows, list) or len(rows) > len(bindings):
        return
    counts = {}
    for mesh in document.get("meshes", []):
        for primitive in mesh["primitives"]:
            index = primitive.get("material")
            counts[index] = counts.get(index, 0) + 1
    seen = set()
    accepted = {}
    for row in rows:
        if not isinstance(row, dict) or type(index := row.get("index")) is not int or index in seen:
            return
        seen.add(index)
        factor = colours.get(index)
        rgba, base = row.get("rgba"), row.get("factor")
        if (
            factor is None or index not in bindings or not bindings[index] or bindings[index] != row.get("material")
            or type(row.get("primitives")) is not int or counts.get(index) != row["primitives"]
            or not all(isinstance(v, list) and len(v) == 4 and all(map(_unit, v)) for v in (rgba, base))
            or array("f", base) != array("f", (*factor.colour, factor.alpha))
        ):
            continue
        accepted[index] = replace(factor, sample=row, verify_mesh=verify_mesh)
    colours.update(accepted)


def material_slot_issue(materials: Iterable[dict[str, Any]]) -> str | None:
    """Returns the first explicitly tagged material that names a different slot."""
    for index, material in enumerate(materials):
        extras = material.get("extras")
        if not isinstance(extras, dict) or INDEX_PROPERTY not in extras:
            continue
        value = extras[INDEX_PROPERTY]
        if type(value) is not int or value != index:
            return f"GLB materials[{index}].extras.{INDEX_PROPERTY} must equal {index}."
    return None


def _unit(value: object) -> bool:
    return type(value) in (float, int) and 0 <= value <= 1


def _rgb(value: object) -> bool:
    return isinstance(value, list) and len(value) == 3 and all(_unit(channel) for channel in value)


def _solid_colour(material: dict[str, Any], colour: Colour) -> Colour | None:
    """Checks the package sample against the mesh's untextured, single-precision finish."""
    extras = material["extras"]
    sample = extras.get("p4kx_solid")
    if not isinstance(sample, dict):
        return None
    pbr = material["pbrMetallicRoughness"]
    metallic = pbr.get("metallicFactor")
    emission = material.get("emissiveFactor")
    if (
        extras.get("p4kx_static_overlay", False) is not False
        or extras.get("p4kx_inferred_colour", False) is not False
        or "metallicRoughnessTexture" in pbr
        or any(key in material for key in ("alphaCutoff", "normalTexture", "emissiveTexture", "occlusionTexture"))
        or material.get("extensions") or pbr.get("extensions")
        or ("emissiveFactor" in material and (not _rgb(emission) or any(emission)))
        or not _unit(metallic) or not _unit(sample.get("metallic"))
        or not _rgb(sample.get("factor")) or not _rgb(sample.get("colour"))
    ):
        return None
    if array("f", (*colour, metallic)) != array("f", (*sample["factor"], sample["metallic"])):
        return None
    return tuple(sample["colour"])


def collect_viewport_colours(
    colours: dict[int, ViewportFactor], document: dict[str, Any], *, tile_tints: Mapping[int, TileTint] | None = None,
) -> None:
    """Collects viewport factors for tagged material slots used by mesh primitives."""
    masked, mapped, unmapped = set(), set(), set()
    for mesh in document.get("meshes", []):
        for row in mesh["primitives"]:
            if "material" not in row:
                continue
            if "COLOR_0" in row["attributes"]:
                masked.add(row["material"])
            if "TEXCOORD_0" in row["attributes"]:
                mapped.add(row["material"])
            else:
                unmapped.add(row["material"])
    for index in masked | mapped:
        material = document["materials"][index]
        extras = material.get("extras")
        if (
            not isinstance(extras, dict) or type(extras.get(INDEX_PROPERTY)) is not int
            or extras[INDEX_PROPERTY] != index
        ):
            continue
        pbr = material.get("pbrMetallicRoughness")
        if not isinstance(pbr, dict) or "baseColorTexture" in pbr:
            continue
        mode = material.get("alphaMode", "OPAQUE")
        cutoff = material.get("alphaCutoff")
        if mode != "OPAQUE" and not (mode == "BLEND" and index in masked) and not (
            mode == "MASK"
            and type(cutoff) in (float, int) and 0 < cutoff <= 1
        ):
            continue
        factor = pbr.get("baseColorFactor")
        if (
            isinstance(factor, list)
            and len(factor) == 4
            and all(_unit(value) for value in factor)
            and (0 < factor[3] < 1 if mode == "BLEND" else factor[3] == 1)
        ):
            colour = tuple(factor[:3])
            tile = tile_tints.get(index) if tile_tints else None
            if tile:
                metallic = pbr.get("metallicFactor")
                if tile.uv_cutoff is not None:
                    if (
                        mode == "MASK" and index not in masked and index not in unmapped
                        and tile.colour == colour and cutoff == tile.uv_cutoff
                        and _unit(metallic) and metallic == tile.metallic and "metallicRoughnessTexture" not in pbr
                        and not material.get("extensions") and not pbr.get("extensions")
                        and set(extras) == {INDEX_PROPERTY}
                    ):
                        colours[index] = ViewportFactor(colour, "mask", factor[3], cutoff, verified_tile=True)
                    continue
                if (
                    index not in masked and mode == "OPAQUE" and tile.colour == colour
                    and type(metallic) in (float, int) and metallic == tile.metallic
                    and "metallicRoughnessTexture" not in pbr
                ):
                    colours[index] = ViewportFactor(
                        colour, "opaque", factor[3], verified_tile=True, complete_uv=index not in unmapped,
                    )
                continue
            solid = None
            if index not in masked:
                if index not in unmapped and mode == "OPAQUE":
                    solid = _solid_colour(material, colour)
                if colour != WHITE and solid is None:
                    continue
            uv_cutoff = cutoff if mode == "MASK" and index not in masked else None
            colours[index] = ViewportFactor(
                colour, mode.lower(), factor[3], uv_cutoff, complete_uv=index not in unmapped, solid_colour=solid,
            )
