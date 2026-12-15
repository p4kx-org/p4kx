# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Static fibre reflection for opaque Cloth surfaces."""

from __future__ import annotations

from collections.abc import Mapping
from typing import NamedTuple

from .material_model import BLACK, WHITE, Colour, MaterialDesc
from .material_surface import metal_share


class ClothSheen(NamedTuple):
    """The Principled sheen inputs for a woven surface."""

    weight: float
    tint: Colour
    roughness: float


def _cloth_maps(desc: MaterialDesc, texture_alpha: Mapping[str, str]) -> bool:
    """Checks the two loaded maps and their channel meanings."""
    diffuse = desc.slot("diffuse")
    normal = desc.slot("normal")
    return (
        diffuse is not None and diffuse.slot.casefold() == "texslot1"
        and normal is not None and normal.slot.casefold() == "texslot2"
        and diffuse.texture != normal.texture
        and texture_alpha.get(diffuse.texture or "") == "none"
        and texture_alpha.get(normal.texture or "") in ("none", "smoothness")
        and all(slot.file.strip() and not slot.file.lstrip().startswith("$") for slot in desc.textures)
    )


def cloth_sheen(
    source: MaterialDesc, usable: MaterialDesc, texture_alpha: Mapping[str, str]
) -> ClothSheen | None:
    """Resolves fibre reflection when the declared and loaded maps cover the full static fabric."""
    if (
        source.shader.casefold() != "cloth"
        or source.gen_mask not in ({"NORMAL_MAP"}, {"NORMAL_MAP", "VERTCOLORS"})
        or source.stated_vertex_colours is not False
        or source.parameters.keys() != {"FiberReflectance", "FiberSmoothness"}
        or source.layers or source.palette or source.stencil
        or source.alpha_mode != "opaque" or source.opacity != 1.0 or source.alpha_test != 0.0
        or source.emission or source.glow != 0.0 or source.emissive != BLACK
        or metal_share(source.specular) != 0.0
        or len(source.textures) != 2 or not _cloth_maps(usable, texture_alpha)
    ):
        return None
    reflectance = source.colour_parameter("FiberReflectance")
    smoothness = source.number("FiberSmoothness")
    if reflectance is None or not all(0.0 <= value <= 1.0 for value in reflectance):
        return None
    if smoothness is None or not 0.0 <= smoothness <= 1.0:
        return None
    # Weight times tint reproduces the linear RGB reflectance without squaring its intensity.
    weight = max(reflectance)
    r, g, b = reflectance
    tint = (r / weight, g / weight, b / weight) if weight else WHITE
    return ClothSheen(weight, tint, 1.0 - smoothness)
