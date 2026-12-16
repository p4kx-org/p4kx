# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Resolves opaque panel paint shared by the surface graph and Solid view."""

from __future__ import annotations

from collections.abc import Iterable

from .material_layers import layer_maps, macro_tiling
from .material_model import BLACK, WHITE, Layer, MaterialDesc, PaletteColours, TextureSlot
from .material_surface import BuildContext, chromatic, metal_share, reads_vertex_colours
from .material_tiles import has_suffix, opaque_tile


def _opaque_layer(source: MaterialDesc) -> bool:
    return (
        source.shader.casefold() == "layer" and not source.palette and not source.layers and not source.stencil
        and source.alpha_mode == "opaque" and not source.alpha_test and source.opacity == 1.0
    )


def _opaque_panel(desc: MaterialDesc) -> bool:
    return _opaque_coat(desc) and "STENCIL_MAP" not in desc.gen_mask


def _opaque_coat(desc: MaterialDesc) -> bool:
    return (
        desc.shader.casefold() == "hardsurface" and not desc.stencil
        and desc.alpha_mode == "opaque" and not desc.alpha_test and desc.opacity == 1.0
        and not desc.emission and not desc.glow and desc.emissive == BLACK
    )


def has_unit_macro(desc: MaterialDesc, context: BuildContext) -> bool:
    """Checks for one colour image shared by unit diffuse and metallic factors."""
    return (
        _opaque_panel(desc) and not desc.layers and not desc.palette and not reads_vertex_colours(desc)
        and desc.diffuse == desc.specular == WHITE and len(desc.textures) == 1
        and "MACRO_AO_MAP" in desc.gen_mask and macro_tiling(desc) == 1.0
        and opaque_tile(desc.textures[0], context) is not None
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


def neutral_stencil_tints(desc: MaterialDesc) -> bool:
    """Checks for an explicit unit override on all three stencil colours."""
    tints = ("StencilDiffuseColor", "StencilDiffuseColor2", "StencilDiffuseColor3")
    return desc.number("StencilTintOverride") == 1 and all(desc.colour_parameter(k) == WHITE for k in tints)


def patterned_coats(desc: MaterialDesc, context: BuildContext) -> tuple[MaterialDesc, MaterialDesc] | None:
    """Returns the two opaque layers beneath a separate neutral UV2 pattern."""
    if (
        not _opaque_coat(desc) or desc.no_draw or len(desc.layers) != 2
        or desc.layers[0].name.casefold() != "primary" or desc.layers[1].name.casefold() != "wear"
        or not neutral_stencil_tints(desc) or (desc.number("UseUV2ForStencil") or 0) <= 0
        or not panel_slots(desc, context, {("texslot7", "other")})
    ):
        return None
    base, worn = (context.materials.get(layer.material) for layer in desc.layers)
    if not base or not worn or not all(_opaque_layer(m) and m.diffuse == WHITE for m in (base, worn)):
        return None
    detail = base.slot("detail")
    other = worn.slot("detail")
    return (base, worn) if detail and other and detail.texture == other.texture else None


def _stencil_images(desc: MaterialDesc, context: BuildContext, paint: PaletteColours) -> bool:
    slots = {slot.slot.casefold(): slot for slot in context.usable(desc).textures}
    if len(slots) != len(desc.textures):
        return False
    pattern = slots.get("texslot7")
    if (
        not pattern or not pattern.texture or pattern.usage != "other" or pattern.u_oscillator
        or not has_suffix(pattern, "diff")
    ):
        return False
    tints = tuple(desc.colour_parameter("StencilDiffuseColor" + index) for index in ("", "2", "3"))
    if tints != (WHITE,) * 3:
        # A uniform grey mask cannot add a second hue to black paint.
        grey = tints[0]
        if (
            len(slots) != 1 or paint.tint != BLACK or not grey or not 0 <= grey[0] < 1
            or tints != ((grey[0],) * 3,) * 3
        ):
            return False
    macro = {"MACRO_AO_MAP", "MACRO_NORMAL_MAP"}
    if len(slots) == 1:
        return not macro.intersection(desc.gen_mask)
    if (
        slots.keys() != {"texslot1", "texslot3", "texslot7"} or not macro <= desc.gen_mask
        or "PARALLAX_OCCLUSION_MAPPING" in desc.gen_mask or not opaque_tile(slots["texslot1"], context)
    ):
        return False
    normal = slots["texslot3"]
    return normal.usage == "normal" and normal.texture is not None and not normal.u_oscillator


def _painted_tile(source: MaterialDesc, context: BuildContext) -> bool:
    if not _opaque_layer(source) or source.diffuse == BLACK or chromatic(source.diffuse):
        return False
    normal = context.usable(source).slot("normal")
    return normal is not None and normal.slot.casefold() == "texslot2"


def reflection_panel(desc: MaterialDesc, context: BuildContext) -> bool:
    """Checks the original panel bindings before stencil inputs are removed."""
    if not _opaque_coat(desc):
        return False
    if "STENCIL_MAP" not in desc.gen_mask:
        return True
    if (
        not context.palette or "IRIDESCENCE" not in desc.gen_mask
        or {"STENCIL_AS_STICKER", "MACRO_HEIGHT_MAP"}.intersection(desc.gen_mask)
        or len(desc.layers) != 2
    ):
        return False
    base, top = desc.layers
    secondary = "SECONDARY_LAYER" in desc.gen_mask
    if (
        secondary == ("WEAR_LAYER" in desc.gen_mask)
        or base.name.casefold() != "primary" or top.name.casefold() != ("secondary" if secondary else "wear")
        or base.material not in context.materials or top.material not in context.materials
    ):
        return False
    paint = context.palette.entry(base.palette)
    weight = desc.number("WearBlendBase")
    if (
        weight is None or not 0 <= weight <= 1 or not paint or not coloured_reflection(paint)
        or not _stencil_images(desc, context, paint) or not _painted_tile(context.materials[base.material], context)
    ):
        return False
    overlay = context.materials[top.material]
    if weight == 0:
        return _opaque_layer(overlay) and (base.palette == top.palette or "USE_DAMAGE_MAP" in desc.gen_mask)
    return base.palette == top.palette and _painted_tile(overlay, context)


def reflected_layer(source: MaterialDesc, paint: PaletteColours) -> bool:
    """Matches opaque layers whose metallic hue comes from the palette reflection."""
    return _opaque_layer(source) and coloured_reflection(paint)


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


def opaque_primary(desc: MaterialDesc, context: BuildContext) -> MaterialDesc | None:
    """Returns the primary coat of an opaque panel with a resolved palette entry."""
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
    return opaque_primary(desc, context) if reads_vertex_colours(desc) else None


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
    return opaque_tile(maps[0], context) if len(maps) == 1 else None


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


def intact_panel_primary(desc: MaterialDesc, context: BuildContext) -> MaterialDesc | None:
    """Returns the sole detailed coat of an intact vertex-blended paint panel."""
    if desc.textures or not _opaque_panel(desc) or not reads_vertex_colours(desc) or not inactive_wear(desc, context):
        return None
    wear = _panel_wear(desc, context)
    binding = desc.layers[0]
    source = context.materials.get(binding.material)
    if (
        not wear or wear.slot("detail") or binding.name.casefold() != "primary"
        or not source or not _opaque_layer(source) or source.diffuse != WHITE
    ):
        return None
    if binding.palette:
        entry = context.palette.entry(binding.palette) if context.palette else None
        return source if entry and metal_share(entry.specular) == 0 else None
    return source if binding.tint_colour and metal_share(source.specular) == 0 else None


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


def paired_palette(desc: MaterialDesc, context: BuildContext, primary: MaterialDesc) -> bool:
    """Checks the two colour tiles for one shared vertex-controlled paint."""
    if (
        "WEAR_LAYER" not in desc.gen_mask or not reads_vertex_colours(desc)
        or len(desc.layers) != 2 or len(desc.layer_shares or ()) != 2
    ):
        return False
    base, wear = desc.layers
    if wear.name.casefold() != "wear" or base.palette != wear.palette:
        return False
    worn = context.materials.get(wear.material)
    return (
        worn is not None and _opaque_layer(worn)
        and all(context.usable(layer).slot("diffuse") for layer in (primary, worn))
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
    primary = opaque_primary(desc, context)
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
    tile = opaque_tile(primary.slot("diffuse"), context)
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
    tile = opaque_tile(primary.slot("diffuse"), context)
    other = opaque_tile(wear.slot("diffuse"), context)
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
