# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Selects authored surface finishes for Blender's single-colour solid view."""

from __future__ import annotations

import re
from array import array
from math import inf, isclose, nextafter

from .graph_groups import LAYER_BLEND
from .graph_spec import GraphSpec
from .material_coverage import primary_cutout
from .material_layers import WEIGHT_EPSILON, layer_reflectance, macro_tiling
from .material_model import BLACK, WHITE, Colour, Layer, MaterialDesc, TextureSlot
from .material_surface import BuildContext, layer_factor, metal_share, reads_vertex_colours
from .viewport_samples import BaseCoat, MetalWear


def _palette_coat(
    desc: MaterialDesc, layer: Layer, source: MaterialDesc, context: BuildContext
) -> BaseCoat | None:
    entry = context.palette.entry(layer.palette) if context.palette else None
    if desc.alpha_mode != "opaque" or source.shader.casefold() != "layer" or source.stencil:
        return None
    if any(slot.usage == "diffuse" and not slot.texture for slot in source.textures):
        return None
    tint = layer_factor(desc, layer, source, entry)
    diffuse = source.slot("diffuse")
    if entry is None:
        if (
            context.palette or not reads_vertex_colours(desc) or desc.layer_shares != (1.0, 0.0)
            or not diffuse or context.texture_alpha.get(diffuse.texture) != "none"
            or source.slot("specular") or metal_share(source.specular) != 0
        ):
            return None
        return BaseCoat(tint, diffuse, source.specular, None, layer.uv_tiling or 1.0, detail=source.slot("detail"))
    if reads_vertex_colours(desc):
        # A dielectric palette uses reflection maps for specular intensity only.
        if metal_share(entry.specular) != 0.0:
            return None
        reflection = None
    else:
        # A unit palette leaves both mapped colours unchanged in the surface graph.
        reflection = source.slot("specular")
        if (
            desc.stated_vertex_colours is not False
            or desc.shader.casefold() != "hardsurface"
            or len(desc.layers) != 1
            or layer.name.casefold() != "primary"
            or layer.palette != "primary"
            or "USE_SPECULAR_MAPS" not in desc.gen_mask
            or tint != WHITE or entry.tint != WHITE or entry.specular != WHITE
            or not (diffuse and reflection)
            or any(source.slot(role) for role in ("blend", "mask", "detail", "occlusion"))
        ):
            return None
    return BaseCoat(tint, diffuse, entry.specular, reflection, layer.uv_tiling or 1.0)


def _matches_masked_tint(desc: MaterialDesc, context: BuildContext, factor: Colour) -> bool:
    shares = desc.layer_shares
    if not shares or len(shares) != len(desc.layers) or not isclose(sum(shares), 1.0, abs_tol=WEIGHT_EPSILON):
        return False
    expected = [0.0, 0.0, 0.0]
    for layer, weight in zip(desc.layers, shares):
        if not weight:
            continue
        if layer.material not in context.materials or layer.wear_tint not in (None, WHITE):
            return False
        colour = layer.tint_colour
        if layer.palette:
            entry = context.palette.entry(layer.palette) if context.palette else None
            if not entry or metal_share(entry.specular) != 1.0:
                return False
            colour = entry.specular
        if not colour:
            return False
        for i, channel in enumerate(colour):
            expected[i] += channel * weight
    return all(isclose(a, b, abs_tol=WEIGHT_EPSILON) for a, b in zip(expected, factor))


def masked_primary(desc: MaterialDesc, context: BuildContext, spec: GraphSpec, factor: Colour) -> bool:
    """Checks the GLB paint mixture on a surface without a live alpha input."""
    if (
        desc.shader.casefold() != "hardsurface" or spec.family != "surface"
        or desc.alpha_mode != "mask" or spec.alpha_mode != "mask"
        or not reads_vertex_colours(desc) or not 0 < desc.alpha_test <= 1
        or desc.stencil or "STENCIL_MAP" in desc.gen_mask or desc.textures or desc.opacity != 1
        or tuple(layer.name.casefold() for layer in desc.layers) != ("primary", "wear")
        or spec.linked("bsdf", "Alpha") or spec.node("bsdf").inputs.get("Alpha", 1.0) != 1
    ):
        return False
    layer = desc.layers[0]
    source = context.materials.get(layer.material) if layer.material else None
    if not source or source.shader.casefold() != "layer" or not _matches_masked_tint(desc, context, factor):
        return False
    diffuse = source.slot("diffuse")
    return (
        factor != WHITE and diffuse is not None and diffuse.texture is not None
        and context.texture_alpha.get(diffuse.texture) == "none"
        and (context.loadable is None or context.loadable(diffuse.texture))
    )


def _primary_weight(desc: MaterialDesc, context: BuildContext, factor: Colour) -> float | None:
    """Resolves a macro-shaded primary mixed only with a non-reflective black coat."""
    shares = desc.layer_shares
    if not shares or shares[0] == 1 and any(shares[1:]):
        return None
    if shares[0] == 1:
        return 1.0
    if (
        len(shares) != 2 or not 0 < shares[0] < 1 or factor != (shares[0],) * 3
        or not isclose(sum(shares), 1.0, abs_tol=WEIGHT_EPSILON)
        or tuple(layer.name.casefold() for layer in desc.layers) != ("primary", "wear")
        or not context.palette or "WEAR_LAYER" not in desc.gen_mask
    ):
        return None
    wear = desc.layers[1]
    source = context.materials.get(wear.material)
    entry = context.palette.entry(wear.palette) if wear.palette else None
    if (
        not source or not entry or wear.wear_tint not in (None, WHITE) or source.shader.casefold() != "layer"
        or metal_share(entry.specular) != 0 or layer_factor(desc, wear, source, entry) != BLACK
    ):
        return None
    return shares[0]


def _flat_primary(
    desc: MaterialDesc, context: BuildContext, spec: GraphSpec, macro: TextureSlot,
) -> Colour | None:
    """Reads a constant colour immediately before the parent macro multiplication."""
    output = spec.linked("bsdf", "Base Color")
    if not output:
        return None
    mix = spec.node(output.key)
    image = spec.linked(mix.key, "B")
    if (
        mix.props.get("blend_type") != "MULTIPLY" or mix.inputs.get("Factor") != 1.0
        or not image or spec.node(image.key).texture != macro.texture
    ):
        return None
    if len(desc.layers) == 1 and desc.layer_shares in (None, (1.0,)):
        return mix.inputs.get("A")
    below = spec.linked(mix.key, "A")
    if (
        not below or len(desc.layers) != 2 or desc.layer_shares != (1.0, 0.0)
        or desc.layers[1].name.casefold() != "wear" or "WEAR_LAYER" not in desc.gen_mask
        or desc.number("WearBlendBase") != 0.0
    ):
        return None
    wear = context.materials.get(desc.layers[1].material)
    blend = spec.node(below.key)
    if not wear or wear.shader.casefold() != "layer" or blend.group != LAYER_BLEND:
        return None
    return blend.inputs.get("Colour A")


def flat_macro_paint(
    desc: MaterialDesc, context: BuildContext, spec: GraphSpec, factor: Colour,
) -> BaseCoat | None:
    """Selects flat palette paint shaded only by a parent macro image."""
    if (
        desc.shader.casefold() != "hardsurface" or "MACRO_AO_MAP" not in desc.gen_mask
        or not desc.layers or not context.palette or not reads_vertex_colours(desc)
        or desc.stencil or "STENCIL_MAP" in desc.gen_mask or desc.alpha_mode != "opaque"
        or desc.alpha_test or desc.opacity != 1.0 or desc.emission or desc.glow or desc.emissive != BLACK
    ):
        return None
    layer = desc.layers[0]
    source = context.materials.get(layer.material)
    if (
        layer.name.casefold() != "primary" or not context.palette.entry(layer.palette)
        or not source or source.shader.casefold() != "layer" or source.palette or source.layers
        or source.stencil or source.alpha_mode != "opaque" or source.alpha_test or source.opacity != 1.0
        or any(slot.usage not in {"normal", "detail", "blend", "gloss"} for slot in source.textures)
    ):
        return None
    maps = [slot for slot in desc.textures if slot.usage != "normal"]
    if len(maps) != 1:
        return None
    macro = maps[0]
    if (
        macro.usage != "diffuse" or macro.slot.casefold() != "texslot1" or not macro.texture
        or context.texture_alpha.get(macro.texture) != "none" or macro.u_oscillator
        or "atlas" in re.split(r"[/\\_.-]", macro.file.casefold())
    ):
        return None
    colour = _flat_primary(desc, context, spec, macro)
    if not colour or not all(isclose(a, b, abs_tol=WEIGHT_EPSILON) for a, b in zip(colour, factor)):
        return None
    # The matched factor already includes the palette's metallic contribution.
    return BaseCoat(factor, None, BLACK, None, 1.0, macro, macro_tiling(desc))


def metal_cutout(
    desc: MaterialDesc, context: BuildContext, spec: GraphSpec, cutoff: float,
) -> BaseCoat | None:
    """Samples an unpainted metal's reflection behind its own diffuse alpha mask."""
    if (
        desc.shader.casefold() != "illum" or desc.stated_vertex_colours is not False
        or desc.layers or desc.palette or desc.stencil or desc.glow or desc.emissive != BLACK
        or desc.diffuse != BLACK or desc.specular != WHITE or desc.opacity != 1
        or "SPECULAR_MAP" not in desc.gen_mask or "DECAL" in desc.gen_mask
        or not 0 < cutoff < 1 or desc.alpha_test != cutoff
        or spec.family != "surface" or spec.alpha_mode != "mask"
        or any(slot.usage not in {"diffuse", "normal", "specular", "displacement"} for slot in desc.textures)
    ):
        return None
    diffuse, reflection = desc.slot("diffuse"), desc.slot("specular")
    if (
        not diffuse or not reflection or context.texture_alpha.get(diffuse.texture) != "opacity"
        or not all(spec.linked("bsdf", socket) for socket in ("Base Color", "Alpha", "Metallic"))
    ):
        return None
    # Illum compares two single-precision inputs with >. BaseCoat includes its lower bound.
    visible = nextafter(array("f", [cutoff])[0], inf)
    return BaseCoat(desc.diffuse, diffuse, desc.specular, reflection, 1.0, cutoff=visible)


def base_coat(desc: MaterialDesc, context: BuildContext, factor: Colour = WHITE) -> BaseCoat | None:
    """Selects an unambiguous base finish for the solid viewport."""
    cutoff = desc.alpha_test if desc.alpha_mode == "mask" and primary_cutout(desc, context) else 0.0
    if (desc.alpha_mode != "opaque" and not cutoff) or desc.stencil or desc.slot("mask") or desc.slot("blend"):
        return None
    shader = desc.shader.casefold()
    vertex = reads_vertex_colours(desc)
    macro = None
    weight = 1.0
    if shader == "illum" and not desc.layers and not desc.palette:
        if not vertex and not desc.slot("diffuse"):
            return None
        source = desc
        tint = desc.diffuse
        repeat = 1.0
    elif shader in {"hardsurface", "layerblend_v2"} and desc.layers:
        macro = desc.slot("diffuse")
        if macro and (
            shader != "hardsurface" or "MACRO_AO_MAP" not in desc.gen_mask
            or not vertex or desc.layers[0].palette
            or (weight := _primary_weight(desc, context, factor)) is None
        ):
            return None
        layer = desc.layers[0]
        if layer.name.casefold() not in {"primary", "baselayer1"}:
            return None
        source = context.materials.get(layer.material)
        if source is None or source.palette or source.layers:
            return None
        if layer.palette:
            return _palette_coat(desc, layer, source, context)
        if not vertex and (
            shader != "hardsurface"
            or len(desc.layers) != 1
            or layer.name.casefold() != "primary"
            or "USE_SPECULAR_MAPS" not in desc.gen_mask
            or source.shader.casefold() != "layer"
            or source.stencil
        ):
            return None
        source = layer_reflectance(desc, layer, source)
        tint = layer_factor(desc, layer, source, None)
        repeat = layer.uv_tiling or 1.0
    else:
        return None
    diffuse, reflection = source.slot("diffuse"), source.slot("specular")
    if not vertex and any(
        slot.usage in {"diffuse", "specular"} and not slot.texture for slot in source.textures
    ):
        return None
    if not (diffuse or reflection or macro):
        return None
    return BaseCoat(
        tint, diffuse, source.specular, reflection, repeat, macro, macro_tiling(desc) if macro else 1.0,
        cutoff=cutoff, weight=weight,
    )


def metal_wear(desc: MaterialDesc, context: BuildContext, spec: GraphSpec) -> MetalWear | None:
    """Resolves a constant metallic foundation and its vertex-controlled wear layer."""
    if (
        desc.alpha_mode != "opaque" or len(desc.layers) != 2 or not reads_vertex_colours(desc)
        or desc.slot("mask") or desc.slot("blend") or desc.stencil
        or desc.layers[1].wear_tint not in (None, WHITE)
    ):
        return None
    link = spec.linked("bsdf", "Base Color")
    if not link:
        return None
    blend = spec.node(link.key)
    if (
        blend.group != LAYER_BLEND or blend.inputs.get("Metallic A") != 1.0
        or blend.inputs.get("Colour A") != WHITE or not spec.linked(blend.key, "Factor")
    ):
        return None
    strength = desc.number("WearBlendBase")
    if strength == 0:
        return MetalWear(WHITE, None, 0.0)
    wear = desc.layers[1]
    source = context.materials.get(wear.material)
    if not source or wear.palette or source.shader.casefold() != "layer":
        return None
    if source.slot("specular") or source.slot("detail") or source.slot("occlusion"):
        return None
    if source.specular == WHITE:
        return MetalWear(WHITE, None, 0.0)
    tint = layer_factor(desc, wear, source, None)
    layer = BaseCoat(tint, source.slot("diffuse"), source.specular, None, wear.uv_tiling or 1.0)
    return MetalWear(WHITE, layer, 1.0 if strength is None else strength)
