# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Verifies GLB material ordinals and retains factors for the solid viewport."""

from collections.abc import Iterable
from dataclasses import dataclass
from typing import Any

from .material_model import Colour

INDEX_PROPERTY = "p4kx_index"


@dataclass(frozen=True, slots=True)
class ViewportFactor:
    """Linear GLB colour and coverage for a slot with an explicit material ordinal."""

    colour: Colour
    alpha_mode: str
    alpha: float
    uv_cutoff: float | None = None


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


def collect_viewport_colours(colours: dict[int, ViewportFactor], document: dict[str, Any]) -> None:
    """Collects vertex-masked tints and explicit white multipliers on mapped surfaces."""
    masked, mapped = set(), set()
    for mesh in document.get("meshes", []):
        for row in mesh["primitives"]:
            if "material" not in row:
                continue
            if "COLOR_0" in row["attributes"]:
                masked.add(row["material"])
            if "TEXCOORD_0" in row["attributes"]:
                mapped.add(row["material"])
    for index in masked | mapped:
        material = document["materials"][index]
        extras = material.get("extras")
        if not isinstance(extras, dict) or extras.get(INDEX_PROPERTY) != index:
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
            and all(type(value) in (float, int) and 0 <= value <= 1 for value in factor)
            and (0 < factor[3] < 1 if mode == "BLEND" else factor[3] == 1)
            and (index in masked or factor[:3] == [1, 1, 1])
        ):
            uv_cutoff = cutoff if mode == "MASK" and index not in masked else None
            colours[index] = ViewportFactor(tuple(factor[:3]), mode.lower(), factor[3], uv_cutoff)
