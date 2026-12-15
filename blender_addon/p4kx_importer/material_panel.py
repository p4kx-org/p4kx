# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Resolves opaque panel paint shared by the surface graph and Solid view."""

from __future__ import annotations

import re

from .material_layers import layer_maps
from .material_model import BLACK, WHITE, MaterialDesc, PaletteColours, TextureSlot
from .material_surface import BuildContext, chromatic, metal_share, reads_vertex_colours


def palette_base(desc: MaterialDesc, context: BuildContext) -> MaterialDesc | None:
    """Returns the opaque primary layer of an unmasked palette finish."""
    if (
        desc.shader.casefold() != "hardsurface" or not desc.layers or not context.palette
        or not reads_vertex_colours(desc) or desc.stencil or "STENCIL_MAP" in desc.gen_mask
        or desc.alpha_mode != "opaque" or desc.alpha_test or desc.opacity != 1.0
        or desc.emission or desc.glow or desc.emissive != BLACK
    ):
        return None
    layer = desc.layers[0]
    source = context.materials.get(layer.material)
    if (
        layer.name.casefold() != "primary" or not context.palette.entry(layer.palette)
        or not source or source.shader.casefold() != "layer" or source.palette or source.layers
        or source.stencil or source.alpha_mode != "opaque" or source.alpha_test or source.opacity != 1.0
    ):
        return None
    return source


def inactive_wear(desc: MaterialDesc, context: BuildContext) -> bool:
    """Checks that the vertex blend leaves the primary layer fully visible."""
    if (
        len(desc.layers) != 2 or desc.layer_shares != (1.0, 0.0)
        or desc.layers[1].name.casefold() != "wear" or "WEAR_LAYER" not in desc.gen_mask
        or desc.number("WearBlendBase") != 0.0
    ):
        return False
    wear = context.materials.get(desc.layers[1].material)
    return wear is not None and wear.shader.casefold() == "layer"


def opaque_diffuse(
    desc: MaterialDesc, context: BuildContext, *, shared: bool = False, detail: TextureSlot | None = None,
) -> TextureSlot | None:
    """Returns the single opaque colour map, excluding known auxiliary inputs."""
    maps = [slot for slot in desc.textures if slot.usage != "normal" and slot is not detail]
    if desc.shader.casefold() == "layer":
        # These layer slots do not contribute to the primary colour.
        auxiliary = {("texslot8", "other")}
        if not shared:
            auxiliary.update({("texslot7", "other"), ("texslot8", "blend")})
        maps = [slot for slot in maps if (slot.slot.casefold(), slot.usage) not in auxiliary]
    if len(maps) != 1:
        return None
    tile = maps[0]
    if (
        tile.usage != "diffuse" or tile.slot.casefold() != "texslot1" or not tile.texture
        or context.texture_alpha.get(tile.texture) != "none" or tile.u_oscillator
        or "atlas" in re.split(r"[/\\_.-]", tile.file.casefold())
    ):
        return None
    return tile


def _panel_wear(desc: MaterialDesc, context: BuildContext) -> MaterialDesc | None:
    """Returns the wear layer for a matching, opaque panel binding."""
    binding = desc.layers[1]
    wear = layer_maps(desc, binding, context.materials[binding.material])
    required = {"VERTCOLORS", "WEAR_LAYER"}
    if (
        not required <= desc.gen_mask <= required | {"USE_DAMAGE_MAP", "USE_DETAIL_MAPS"}
        or desc.palette != desc.layers[0].palette or binding.palette not in (None, desc.palette)
        or wear.palette or wear.layers or wear.stencil
        or wear.alpha_mode != "opaque" or wear.alpha_test or wear.opacity != 1.0
    ):
        return None
    return wear


def shared_wear_tile(desc: MaterialDesc, context: BuildContext, tile: TextureSlot) -> bool:
    """Checks the inactive wear layer against the primary panel image."""
    wear = _panel_wear(desc, context)
    if not wear:
        return False
    other = opaque_diffuse(wear, context, shared=True)
    return other is not None and other.texture == tile.texture


def _panel_slots(
    source: MaterialDesc, context: BuildContext, *layouts: set[tuple[str, str]],
) -> bool:
    """Checks authored slots before unavailable images can disappear from the graph."""
    slots = {(slot.slot.casefold(), slot.usage) for slot in source.textures}
    if len(slots) != len(source.textures) or slots not in layouts:
        return False
    return all(
        slot.texture and not slot.u_oscillator and (context.loadable is None or context.loadable(slot.texture))
        for slot in source.textures
    )


def matches_panel_wear(desc: MaterialDesc, context: BuildContext, tile: TextureSlot) -> bool:
    """Checks the inactive paint binding or the unbound black layer without diffuse input."""
    binding = desc.layers[1]
    if binding.palette:
        return binding.palette == desc.layers[0].palette
    wear = context.materials[binding.material]
    if wear.diffuse != BLACK or wear.slot("diffuse"):
        return shared_wear_tile(desc, context, tile)
    if not _panel_wear(desc, context):
        return False
    primary = context.materials[desc.layers[0].material]
    normal = {("texslot2", "normal")}
    return (
        primary.number("DetailDiffuse") is not None
        and _panel_slots(wear, context, normal, normal | {("texslot6", "specular"), ("texslot8", "other")})
        and _panel_slots(primary, context, normal | {
            ("texslot1", "diffuse"), ("texslot7", "detail"), ("texslot8", "other"),
        })
    )


def coloured_panel(desc: MaterialDesc, context: BuildContext) -> PaletteColours | None:
    """Selects a low-luminance coloured reflection on a verified shared tile."""
    entry = context.palette.entry(desc.palette) if context.palette else None
    if (
        not entry or entry.tint in (BLACK, WHITE)
        or not chromatic(entry.specular) or metal_share(entry.specular) != 0.0
        or desc.textures or "USE_DETAIL_MAPS" in desc.gen_mask or not inactive_wear(desc, context)
    ):
        return None
    source = palette_base(desc, context)
    if not source or source.diffuse != WHITE:
        return None
    primary = layer_maps(desc, desc.layers[0], source)
    tile = opaque_diffuse(primary, context, shared=True)
    if not tile or not shared_wear_tile(desc, context, tile):
        return None
    if context.loadable is not None and not context.loadable(tile.texture):
        return None
    return entry


def coloured_reflection(paint: PaletteColours) -> bool:
    """Matches the textured preview's channel comparison for coloured metal."""
    return all(s >= d for s, d in zip(paint.specular, paint.tint))
