# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Resolves colour tiles blended by inverse vertex red on opaque paint."""

from __future__ import annotations

from dataclasses import replace
from math import isclose

from .graph_groups import LAYER_BLEND, WEAR
from .graph_spec import GraphSpec, NodeSpec
from .material_layers import WEIGHT_EPSILON, macro_tiling
from .material_model import BLACK, WHITE, Colour, Layer, MaterialDesc, TextureSlot
from .material_panel import opaque_diffuse, palette_base, panel_slots, patterned_coats
from .material_surface import BuildContext, chromatic, metal_share
from .material_tiles import is_atlas
from .viewport_colour import detail_base, image_input, metal_wear, multiplies_image, tinted_image
from .viewport_samples import BaseCoat, VertexWear

_NORMAL = {"MACRO_NORMAL_MAP", "WEAR_LAYER", "USE_DAMAGE_MAP"}
_SHADED = _NORMAL | {"MACRO_AO_MAP", "VERTCOLORS", "USE_DETAIL_MAPS"}
_PATTERN = {"VERTCOLORS", "USE_DAMAGE_MAP", "WEAR_LAYER", "STENCIL_MAP"}
_PATTERN_SPECULAR = _PATTERN | {"USE_SPECULAR_MAPS"}
_COLOUR = {("texslot1", "diffuse"), ("texslot2", "normal")}
_PANEL = _COLOUR | {("texslot7", "detail"), ("texslot8", "blend")}


def _vertex_weight(spec: GraphSpec, blend: NodeSpec, strength: float) -> bool:
    weight = spec.linked(blend.key, "Factor")
    if not weight or weight.socket != 0:
        return False
    scale = spec.node(weight.key)
    inverse = spec.linked(scale.key, 0)
    if (
        scale.kind != "ShaderNodeMath" or scale.props.get("operation") != "MULTIPLY"
        or scale.inputs.get(1) != strength or spec.linked(scale.key, 1)
        or not inverse or inverse.socket != 0
    ):
        return False
    subtract = spec.node(inverse.key)
    channel = spec.linked(subtract.key, 1)
    if (
        subtract.kind != "ShaderNodeMath" or subtract.props.get("operation") != "SUBTRACT"
        or subtract.inputs.get(0) != 1.0 or spec.linked(subtract.key, 0)
        or not channel or channel.socket != "Red"
    ):
        return False
    split = spec.node(channel.key)
    source = spec.linked(split.key, "Color")
    return bool(
        split.kind == "ShaderNodeSeparateColor" and source and source.socket == "Color"
        and spec.node(source.key).kind == "ShaderNodeVertexColor"
    )


def _vertex_blend(spec: GraphSpec, macro: TextureSlot | None, strength: float) -> NodeSpec | None:
    link = spec.linked("bsdf", "Base Color")
    if macro:
        if not link or link.socket != "Result" or not multiplies_image(spec, spec.node(link.key), "B", macro):
            return None
        link = spec.linked(link.key, "A")
    if not link or link.socket != "Colour":
        return None
    blend = spec.node(link.key)
    return blend if blend.group == LAYER_BLEND and _vertex_weight(spec, blend, strength) else None


def vertex_wear(
    desc: MaterialDesc, context: BuildContext, spec: GraphSpec, coat: BaseCoat,
) -> BaseCoat | VertexWear:
    """Uses a verified vertex mask for black wear or a constant metal base."""
    strength = desc.number("WearBlendBase")
    if (
        desc.alpha_mode != "opaque" or desc.stated_vertex_colours is not True
        or desc.shader.casefold() != "hardsurface" or len(desc.layers) != 2
        or strength is None or not 0 < strength <= 1 or not _vertex_blend(spec, coat.macro, strength)
    ):
        return coat
    if coat.weight < 1:
        if not isclose(strength, 1.0 - coat.weight, abs_tol=WEIGHT_EPSILON):
            return coat
        black = BaseCoat(BLACK, None, BLACK, None, 1.0)
        return VertexWear(replace(coat, weight=1.0), black, strength, fallback=coat)
    wear = metal_wear(desc, context, spec)
    return replace(wear, fallback=coat) if wear else coat


def _input_blend(spec: GraphSpec, macro: TextureSlot | None, strength: float) -> tuple[NodeSpec, NodeSpec] | None:
    blend = _vertex_blend(spec, macro, strength)
    if not blend:
        return None
    worn = spec.linked(blend.key, "Colour B")
    if not worn or worn.socket != "Colour":
        return None
    node = spec.node(worn.key)
    if (
        node.group != WEAR or node.inputs.get("Wear Tint") != WHITE or spec.linked(node.key, "Wear Tint")
        or node.inputs.get("Wear") != strength or spec.linked(node.key, "Wear")
    ):
        return None
    return blend, node


def _panel_input(spec: GraphSpec, node: NodeSpec, socket: str, coat: BaseCoat) -> bool:
    link = spec.linked(node.key, socket)
    if not link or link.socket != "Result" or not coat.detail or not coat.diffuse:
        return False
    mix = spec.node(link.key)
    metallic = metal_share(coat.specular)
    if metallic:
        lower = spec.linked(mix.key, "A")
        if (
            mix.kind != "ShaderNodeMix" or mix.props.get("blend_type") != "MIX"
            or mix.inputs.get("Factor") != metallic or spec.linked(mix.key, "Factor")
            or mix.inputs.get("B") != coat.specular or spec.linked(mix.key, "B")
            or not lower or lower.socket != "Result"
        ):
            return False
        mix = spec.node(lower.key)
    source = detail_base(spec, mix, coat.detail)
    return bool(source and tinted_image(spec, source, coat.diffuse, coat.tint))


def _matches_factor(
    coat: BaseCoat, worn: Colour, weight: float, factor: Colour,
) -> bool:
    metal = metal_share(coat.specular)
    for tint, reflection, wear, actual in zip(coat.tint, coat.specular, worn, factor):
        primary = tint + (reflection - tint) * metal
        if not isclose(primary + (wear - primary) * weight, actual, abs_tol=WEIGHT_EPSILON):
            return False
    return True


def _wear_strength(desc: MaterialDesc, spec: GraphSpec) -> float | None:
    if (
        len(desc.layers) != 2 or desc.gen_mask not in (_NORMAL, _SHADED, _PATTERN, _PATTERN_SPECULAR)
        or desc.stated_vertex_colours is not True or desc.layers[1].name.casefold() != "wear"
        or desc.layers[1].wear_tint != WHITE or desc.layers[0].palette != desc.palette
        or spec.family != "surface" or spec.alpha_mode != "opaque" or spec.linked("bsdf", "Alpha")
        or spec.node("bsdf").inputs.get("Alpha", 1.0) != 1.0
    ):
        return None
    weight = desc.number("WearBlendBase")
    shares = desc.layer_shares
    if (
        not weight or not 0 < weight < 1 or not shares or len(shares) != 2
        or not isclose(shares[1], weight, abs_tol=WEIGHT_EPSILON)
        or not isclose(sum(shares), 1.0, abs_tol=WEIGHT_EPSILON)
    ):
        return None
    return weight


def _tinted_coat(
    spec: GraphSpec, context: BuildContext, binding: Layer, source: MaterialDesc, node: NodeSpec, socket: str,
) -> BaseCoat | None:
    # The opaque blend uses only RGB, even when the diffuse tile also carries alpha.
    tile = source.slot("diffuse")
    entry = context.palette.entry(binding.palette) if context.palette else None
    link = spec.linked(node.key, socket)
    if (
        not tile or is_atlas(tile) or context.texture_alpha.get(tile.texture) not in {"none", "opacity"}
        or not entry or metal_share(entry.specular) or not link or link.socket != "Result"
        or not tinted_image(spec, spec.node(link.key), tile, entry.tint)
    ):
        return None
    return BaseCoat(entry.tint, tile, entry.specular, None, binding.uv_tiling or 1.0)


def _pattern_paint(
    desc: MaterialDesc, context: BuildContext, spec: GraphSpec, factor: Colour, weight: float,
) -> VertexWear | None:
    pair = patterned_coats(desc, context)
    nodes = _input_blend(spec, None, weight)
    if (
        not pair or not nodes or not panel_slots(pair[0], context, _PANEL)
        or not panel_slots(pair[1], context, _COLOUR | {("texslot6", "specular"), ("texslot7", "detail")})
    ):
        return None
    base = _tinted_coat(spec, context, desc.layers[0], pair[0], nodes[0], "Colour A")
    worn = _tinted_coat(spec, context, desc.layers[1], pair[1], nodes[1], "Colour")
    if not base or not worn or not _matches_factor(base, worn.tint, weight, factor):
        return None
    return VertexWear(base, worn, weight)


def weathered_paint(
    desc: MaterialDesc, context: BuildContext, spec: GraphSpec, factor: Colour,
) -> BaseCoat | VertexWear | None:
    """Checks the package swatch and the two mapped inputs of a vertex-controlled finish."""
    weight = _wear_strength(desc, spec)
    if weight is None:
        return None
    if "STENCIL_MAP" in desc.gen_mask:
        return _pattern_paint(desc, context, spec, factor, weight)
    source = palette_base(desc, context)
    worn = context.materials.get(desc.layers[1].material)
    if (
        not source or source.diffuse != WHITE or not panel_slots(source, context, _PANEL)
        or not worn or worn.shader.casefold() != "layer" or worn.stencil or worn.layers or worn.palette
        or worn.alpha_mode != "opaque" or worn.alpha_test or worn.opacity != 1.0
    ):
        return None
    shaded = desc.gen_mask == _SHADED
    parent = {("texslot3", "normal")}
    if shaded:
        parent.add(("texslot1", "diffuse"))
    if not panel_slots(desc, context, parent) or not panel_slots(worn, context, _COLOUR if shaded else _PANEL):
        return None
    entry = context.palette.entry(desc.palette) if context.palette else None
    if not entry or chromatic(entry.specular):
        return None
    detail = source.slot("detail")
    primary = opaque_diffuse(source, context, detail=detail)
    secondary = opaque_diffuse(worn, context, detail=worn.slot("detail"))
    macro = opaque_diffuse(desc, context) if shaded else None
    if not primary or not secondary or not detail or (shaded and not macro):
        return None
    base = BaseCoat(
        entry.tint, primary, entry.specular, None, desc.layers[0].uv_tiling or 1.0, macro, macro_tiling(desc), detail,
    )
    nodes = _input_blend(spec, macro, weight)
    if not nodes or not _panel_input(spec, nodes[0], "Colour A", base):
        return None
    _, weathering = nodes
    if not shaded:
        if (
            desc.layers[1].palette == desc.palette and worn.diffuse == WHITE
            and desc.layers[0].uv_tiling == desc.layers[1].uv_tiling and primary == secondary
            and detail == worn.slot("detail") and _panel_input(spec, weathering, "Colour", base)
            and _matches_factor(base, BLACK, 0.0, factor)
        ):
            return base
        return None
    if (
        desc.layers[1].palette or desc.layers[1].tint_colour != WHITE or metal_share(worn.specular)
        or not image_input(spec, weathering, "Colour", secondary)
        or not _matches_factor(base, worn.diffuse, weight, factor)
    ):
        return None
    layer = BaseCoat(WHITE, secondary, BLACK, None, desc.layers[1].uv_tiling or 1.0, macro, base.macro_repeat)
    return VertexWear(base, layer, weight)
