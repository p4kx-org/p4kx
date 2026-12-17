# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Selects the image and linear colour factors of an opaque Illum finish."""

from __future__ import annotations

import re
from dataclasses import dataclass

from .glb_material_slots import TileTint
from .material_model import BLACK, MaterialDesc, TextureSlot
from .material_surface import DARK_DIFFUSE, BuildContext, chromatic, luminance, metal_share, reads_vertex_colours


@dataclass(frozen=True, slots=True)
class IllumTile:
    """The package image with its untextured mesh and textured shader factors."""

    image: TextureSlot
    plain: TileTint
    textured: TileTint


def is_atlas(tile: TextureSlot) -> bool:
    """Checks for an atlas token in the texture path."""
    return "atlas" in re.split(r"[/\\_.-]", tile.file.casefold())


def opaque_tile(tile: TextureSlot | None, context: BuildContext) -> TextureSlot | None:
    """Returns a static diffuse image without an opacity channel or atlas."""
    if (
        not tile or tile.usage != "diffuse" or tile.slot.casefold() != "texslot1" or not tile.texture
        or context.texture_alpha.get(tile.texture) != "none" or tile.u_oscillator
        or is_atlas(tile)
    ):
        return None
    return tile


def _same_sample(first: TextureSlot, second: TextureSlot) -> bool:
    """Checks the image and static UV transform of both bindings."""
    return (
        bool(first.texture) and first.texture == second.texture and first.file.casefold() == second.file.casefold()
        and first.tiling == second.tiling and first.offset == second.offset
        and not first.u_oscillator and not second.u_oscillator
    )


def illum_tile(desc: MaterialDesc, context: BuildContext) -> IllumTile | None:
    """Selects a single diffuse or reflected colour source for an opaque metal panel."""
    if (
        desc.shader.casefold() != "illum" or desc.no_draw or desc.layers or desc.palette or desc.stencil
        or "NORMAL_MAP" not in desc.gen_mask or "STENCIL_MAP" in desc.gen_mask
        or desc.alpha_mode != "opaque" or desc.opacity != 1.0 or desc.alpha_test
        or desc.emission or desc.glow or desc.emissive != BLACK or reads_vertex_colours(desc)
        or luminance(desc.diffuse) >= DARK_DIFFUSE
    ):
        return None
    slots = {slot.slot.casefold(): slot for slot in context.usable(desc).textures}
    if len(slots) != len(desc.textures):
        return None
    diffuse = TileTint(desc.diffuse, 0.0)
    if "BLENDLAYER" not in desc.gen_mask:
        image = _coating(desc, context, slots)
        return IllumTile(image, diffuse, diffuse) if image else None
    image = _shared_metal(desc, context, slots)
    if not image:
        return None
    reflection = TileTint(desc.specular, 1.0)
    plain = reflection if metal_share(desc.specular) == 1 else diffuse
    return IllumTile(image, plain, reflection)


def _coating(
    desc: MaterialDesc, context: BuildContext, slots: dict[str, TextureSlot],
) -> TextureSlot | None:
    """Keeps the diffuse multiplier of coated metal without a mapped reflection."""
    if (
        slots.keys() != {"texslot1", "texslot2"} or "SPECULAR_MAP" in desc.gen_mask
        or not desc.surface_type.casefold().startswith("metal")
        or chromatic(desc.diffuse) or not chromatic(desc.specular) or not 0 < metal_share(desc.specular) < 1
    ):
        return None
    tile = opaque_tile(slots["texslot1"], context)
    normal = slots["texslot2"]
    if not tile or not has_suffix(tile, "diff") or normal.usage != "normal" or not normal.texture:
        return None
    return tile


def _shared_metal(
    desc: MaterialDesc, context: BuildContext, slots: dict[str, TextureSlot],
) -> TextureSlot | None:
    """Returns the common colour source of an opaque Illum metal blend."""
    if any(key.casefold() == "blendlayer2tiling" and desc.number(key) != 1.0 for key in desc.parameters):
        return None
    expected = {"texslot1", "texslot2", "texslot3", "texslot9", "texslot12"}
    if "SPECULAR_MAP" in desc.gen_mask:
        expected.update({"texslot4", "texslot10"})
    if slots.keys() != expected:
        return None
    tile = opaque_tile(slots["texslot1"], context)
    other = slots["texslot9"]
    normal, second = slots["texslot2"], slots["texslot3"]
    mask = slots["texslot12"]
    if (
        not tile or not has_suffix(tile, "diff") or other.usage != "other" or not other.texture
        or normal.usage != "normal" or second.usage != "normal" or not normal.texture or not second.texture
        or mask.usage != "other" or not mask.texture
    ):
        return None
    if "texslot4" in slots:
        return _shared_reflection(desc, context, slots)
    if (
        chromatic(desc.specular) or metal_share(desc.specular) < 1 or not has_suffix(mask, "blnd")
        or not _same_sample(tile, other) or not _same_sample(normal, second)
    ):
        return None
    return tile


def _shared_reflection(
    desc: MaterialDesc, context: BuildContext, slots: dict[str, TextureSlot],
) -> TextureSlot | None:
    """Matches the single reflectance map shared by two masked metal finishes."""
    first, second = slots["texslot4"], slots["texslot10"]
    if (
        not desc.surface_type.casefold().startswith("metal")
        or chromatic(desc.diffuse) or not chromatic(desc.specular) or metal_share(desc.specular) == 0
        or any(s <= d for s, d in zip(desc.specular, desc.diffuse))
        or first.usage != "specular" or second.usage != "specular" or not _same_sample(first, second)
        or not first.texture or context.texture_alpha.get(first.texture) != "none"
        or not has_suffix(first, "spec") or not has_suffix(slots["texslot9"], "diff")
        or not has_suffix(slots["texslot12"], "mix")
        or is_atlas(first)
    ):
        return None
    return first


def has_suffix(slot: TextureSlot, suffix: str) -> bool:
    """Matches the final nonnumeric suffix of a texture stem."""
    stem = slot.file.replace("\\", "/").rsplit("/", 1)[-1].rsplit(".", 1)[0]
    return re.search(rf"_{suffix}(?:_[0-9]+)*$", stem.casefold()) is not None
