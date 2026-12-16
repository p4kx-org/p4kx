# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Resolves opaque panel paint shared by the surface graph and Solid view."""

from __future__ import annotations

import re
from collections.abc import Iterable

from .glb_material_slots import TileTint
from .material_layers import layer_maps
from .material_model import BLACK, WHITE, Layer, MaterialDesc, PaletteColours, TextureSlot
from .material_surface import DARK_DIFFUSE, BuildContext, chromatic, luminance, metal_share, reads_vertex_colours


def _opaque_layer(source: MaterialDesc) -> bool:
    return (
        source.shader.casefold() == "layer" and not source.palette and not source.layers and not source.stencil
        and source.alpha_mode == "opaque" and not source.alpha_test and source.opacity == 1.0
    )


def _opaque_panel(desc: MaterialDesc) -> bool:
    return (
        desc.shader.casefold() == "hardsurface" and not desc.stencil and "STENCIL_MAP" not in desc.gen_mask
        and desc.alpha_mode == "opaque" and not desc.alpha_test and desc.opacity == 1.0
        and not desc.emission and not desc.glow and desc.emissive == BLACK
    )


def opaque_macro_maps(materials: Iterable[MaterialDesc]) -> set[str]:
    """Finds images used exclusively as RGB occlusion on opaque layered paint."""
    macro = set()
    shared = set()
    for desc in materials:
        masked = desc.layers and _opaque_panel(desc) and "MACRO_AO_MAP" in desc.gen_mask
        diffuse = desc.slot("diffuse") if masked else None
        for slot in desc.textures:
            if slot.texture:
                target = macro if slot is diffuse else shared
                target.add(slot.texture)
    return macro - shared


def reflected_layer(parent: MaterialDesc, source: MaterialDesc, paint: PaletteColours) -> bool:
    """Matches opaque layers whose metallic hue comes from the palette reflection."""
    return _opaque_panel(parent) and _opaque_layer(source) and coloured_reflection(paint)


def bare_metal_tile(
    parent: MaterialDesc, layer: Layer, source: MaterialDesc, context: BuildContext,
) -> TextureSlot | None:
    """Returns the sole colour source of an unpainted metal layer."""
    if (
        layer.palette or not _opaque_panel(parent) or not _opaque_layer(source)
        or any(slot.usage == "diffuse" for slot in context.materials[source.id].textures)
        or parent.slot("mask") or parent.slot("blend")
    ):
        return None
    tile = source.slot("specular")
    if not tile or tile.slot.casefold() != "texslot6" or not tile.texture:
        return None
    if source.diffuse == BLACK:
        return tile
    if layer.tint_colour not in (None, WHITE) or "USE_SPECULAR_MAPS" not in parent.gen_mask:
        return None
    return tile if metal_share(source.specular) == 1.0 else None


def _opaque_primary(desc: MaterialDesc, context: BuildContext) -> MaterialDesc | None:
    if not desc.layers or not context.palette or not _opaque_panel(desc):
        return None
    layer = desc.layers[0]
    source = context.materials.get(layer.material)
    if (
        layer.name.casefold() != "primary" or not context.palette.entry(layer.palette)
        or not source or not _opaque_layer(source)
    ):
        return None
    return source


def palette_base(desc: MaterialDesc, context: BuildContext) -> MaterialDesc | None:
    """Returns the opaque primary layer of a vertex-controlled palette finish."""
    return _opaque_primary(desc, context) if reads_vertex_colours(desc) else None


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
    return _opaque_tile(maps[0], context) if len(maps) == 1 else None


def _is_atlas(tile: TextureSlot) -> bool:
    return "atlas" in re.split(r"[/\\_.-]", tile.file.casefold())


def _opaque_tile(tile: TextureSlot | None, context: BuildContext) -> TextureSlot | None:
    if (
        not tile or tile.usage != "diffuse" or tile.slot.casefold() != "texslot1" or not tile.texture
        or context.texture_alpha.get(tile.texture) != "none" or tile.u_oscillator
        or _is_atlas(tile)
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


def metal_tile_factor(desc: MaterialDesc) -> TileTint:
    """Matches the untextured mesh factor before the package supplies the metal image."""
    if metal_share(desc.specular) < 1:
        return TileTint(desc.diffuse, 0.0)
    return TileTint(desc.specular, 1.0)


def shared_metal_tile(desc: MaterialDesc, context: BuildContext) -> TextureSlot | None:
    """Returns the common colour source of an opaque Illum metal blend."""
    if (
        desc.shader.casefold() != "illum" or desc.no_draw or desc.layers or desc.palette or desc.stencil
        or not {"BLENDLAYER", "NORMAL_MAP"} <= desc.gen_mask
        or "STENCIL_MAP" in desc.gen_mask
        or desc.alpha_mode != "opaque" or desc.opacity != 1.0 or desc.alpha_test
        or desc.emission or desc.glow or desc.emissive != BLACK or reads_vertex_colours(desc)
        or luminance(desc.diffuse) >= DARK_DIFFUSE
    ):
        return None
    if any(key.casefold() == "blendlayer2tiling" and desc.number(key) != 1.0 for key in desc.parameters):
        return None
    slots = {slot.slot.casefold(): slot for slot in context.usable(desc).textures}
    expected = {"texslot1", "texslot2", "texslot3", "texslot9", "texslot12"}
    if "SPECULAR_MAP" in desc.gen_mask:
        expected.update({"texslot4", "texslot10"})
    if slots.keys() != expected or len(desc.textures) != len(expected):
        return None
    tile = _opaque_tile(slots["texslot1"], context)
    other = slots["texslot9"]
    normal, second = slots["texslot2"], slots["texslot3"]
    mask = slots["texslot12"]
    if (
        not tile or not _has_suffix(tile, "diff") or other.usage != "other" or not other.texture
        or normal.usage != "normal" or second.usage != "normal" or not normal.texture or not second.texture
        or mask.usage != "other" or not mask.texture
    ):
        return None
    if "texslot4" in slots:
        return _shared_reflection(desc, context, slots)
    if (
        chromatic(desc.specular) or metal_share(desc.specular) < 1 or not _has_suffix(mask, "blnd")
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
        or not _has_suffix(first, "spec") or not _has_suffix(slots["texslot9"], "diff")
        or not _has_suffix(slots["texslot12"], "mix")
        or _is_atlas(first)
    ):
        return None
    return first


def _has_suffix(slot: TextureSlot, suffix: str) -> bool:
    """Matches the final nonnumeric suffix of a texture stem."""
    stem = slot.file.replace("\\", "/").rsplit("/", 1)[-1].rsplit(".", 1)[0]
    return re.search(rf"_{suffix}(?:_[0-9]+)*$", stem.casefold()) is not None


def _panel_wear(desc: MaterialDesc, context: BuildContext) -> MaterialDesc | None:
    """Returns the wear layer for a matching, opaque panel binding."""
    binding = desc.layers[1]
    wear = layer_maps(desc, binding, context.materials[binding.material])
    required = {"VERTCOLORS", "WEAR_LAYER"}
    if (
        not required <= desc.gen_mask <= required | {"USE_DAMAGE_MAP", "USE_DETAIL_MAPS"}
        or desc.palette != desc.layers[0].palette or binding.palette not in (None, desc.palette)
        or not _opaque_layer(wear)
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


def panel_slots(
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


def single_palette_tile(
    desc: MaterialDesc, context: BuildContext,
) -> tuple[PaletteColours, TextureSlot] | None:
    """Matches a single dielectric paint with no vertex blend or parent image."""
    if (
        desc.stated_vertex_colours is not False or desc.textures or len(desc.layers) != 1
        or desc.layer_shares != (1.0,) or desc.palette != desc.layers[0].palette
        or desc.gen_mask != {"VERTCOLORS", "USE_DAMAGE_MAP", "USE_DETAIL_MAPS"}
    ):
        return None
    primary = _opaque_primary(desc, context)
    entry = context.palette.entry(desc.palette) if context.palette else None
    if (
        not primary or primary.diffuse != WHITE or "STENCIL_MAP" in primary.gen_mask
        or primary.emission or primary.glow or primary.emissive != BLACK
        or not entry or entry.tint in (BLACK, WHITE) or chromatic(entry.specular) or metal_share(entry.specular)
        or not panel_slots(primary, context, {
            ("texslot1", "diffuse"), ("texslot2", "normal"), ("texslot7", "other"), ("texslot8", "other"),
        })
    ):
        return None
    tile = _opaque_tile(primary.slot("diffuse"), context)
    return (entry, tile) if tile else None


def _shared_height(
    desc: MaterialDesc, context: BuildContext, primary: MaterialDesc, wear: MaterialDesc,
) -> bool:
    flags = {"PARALLAX_OCCLUSION_MAPPING", "USE_DAMAGE_MAP", "WEAR_LAYER", "USE_DETAIL_MAPS"}
    common = {
        ("texslot1", "diffuse"), ("texslot2", "normal"), ("texslot3", "displacement"), ("texslot6", "specular"),
    }
    height, worn_height = primary.slot("displacement"), wear.slot("displacement")
    return (
        flags <= desc.gen_mask <= flags | {"VERTCOLORS"}
        and all(layer.palette == desc.palette for layer in desc.layers)
        and panel_slots(primary, context, common | {("texslot8", "blend")})
        and panel_slots(wear, context, common)
        and height is not None and worn_height is not None and height.texture == worn_height.texture
    )


def _dormant_detail(
    desc: MaterialDesc, context: BuildContext, primary: MaterialDesc, wear: MaterialDesc,
) -> bool:
    """Checks that the authored detail map is absent from the resolved paint."""
    base, worn = desc.layers
    authored = context.materials[base.material]
    if (
        desc.gen_mask != {"PARALLAX_OCCLUSION_MAPPING", "VERTCOLORS", "USE_DAMAGE_MAP", "WEAR_LAYER"}
        or desc.palette != base.palette or not context.palette or not context.palette.entry(worn.palette)
        or primary.slot("detail") or authored.number("DetailDiffuse") is None
    ):
        return False
    common = {("texslot1", "diffuse"), ("texslot2", "normal")}
    blend = common | {("texslot8", "blend")}
    layouts = [blend | {("texslot7", "detail")}]
    if worn.palette == base.palette:
        layouts.append(common | {("texslot7", "detail"), ("texslot8", "other")})
    return panel_slots(authored, context, *layouts) and panel_slots(wear, context, blend)


def _parallax_tile(desc: MaterialDesc, context: BuildContext, primary: MaterialDesc) -> TextureSlot | None:
    """Selects the active diffuse image from a verified parallax paint pair."""
    wear = context.materials[desc.layers[1].material]
    if desc.stated_vertex_colours is not True or not _opaque_layer(wear) or wear.diffuse != WHITE:
        return None
    if not (_shared_height(desc, context, primary, wear) or _dormant_detail(desc, context, primary, wear)):
        return None
    tile = _opaque_tile(primary.slot("diffuse"), context)
    other = _opaque_tile(wear.slot("diffuse"), context)
    return tile if tile and other and tile.texture != other.texture else None


def _black_wear(desc: MaterialDesc, context: BuildContext) -> bool:
    wear = _panel_wear(desc, context)
    if not wear or wear.diffuse != BLACK:
        return False
    primary = context.materials[desc.layers[0].material]
    normal = {("texslot2", "normal")}
    full = normal | {("texslot6", "specular"), ("texslot8", "other")}
    layouts = (full,) if desc.layers[1].palette else (normal, full)
    return (
        primary.number("DetailDiffuse") is not None
        and panel_slots(wear, context, *layouts)
        and panel_slots(primary, context, normal | {
            ("texslot1", "diffuse"), ("texslot7", "detail"), ("texslot8", "other"),
        })
    )


def panel_tile(
    desc: MaterialDesc, context: BuildContext, primary: MaterialDesc, detail: TextureSlot | None,
) -> TextureSlot | None:
    """Checks the primary colour input against the inactive wear binding."""
    binding = desc.layers[1]
    if "PARALLAX_OCCLUSION_MAPPING" in desc.gen_mask:
        return _parallax_tile(desc, context, primary)
    tile = opaque_diffuse(primary, context, shared=binding.palette is None, detail=detail)
    if not tile:
        return None
    if binding.palette:
        if binding.palette != desc.layers[0].palette:
            return None
        if not detail:
            return tile
        if "USE_DETAIL_MAPS" not in desc.gen_mask:
            return None
    else:
        wear = context.materials[binding.material]
        if wear.diffuse != BLACK or wear.slot("diffuse"):
            return tile if shared_wear_tile(desc, context, tile) else None
    return tile if _black_wear(desc, context) else None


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
    return chromatic(paint.specular) and all(s >= d for s, d in zip(paint.specular, paint.tint))
