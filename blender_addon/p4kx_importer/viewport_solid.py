# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Validates the colour sources of a packaged Solid swatch."""

from __future__ import annotations

from .graph_spec import GraphSpec
from .material_model import BLACK, WHITE, MaterialDesc
from .material_surface import BuildContext
from .material_tiles import is_atlas


def _separate_pattern(desc: MaterialDesc) -> bool:
    """Distinguishes a separate pattern from a mask that blends the paint layers."""
    if desc.shader.casefold() != "hardsurface" or len(desc.layers) != 2 or desc.slot("blend"):
        return False
    if tuple(layer.name.casefold() for layer in desc.layers) != ("primary", "wear"):
        return False
    pattern = [slot for slot in desc.textures if slot.slot.casefold() == "texslot7"]
    if len(pattern) != 1 or any(s.usage == "mask" and s is not pattern[0] for s in desc.textures):
        return False
    if "STENCIL_AS_STICKER" in desc.gen_mask:
        return pattern[0].usage == "displacement"
    if pattern[0].usage != "mask":
        return False
    if (desc.number("UseUV2ForStencil") or 0) > 0:
        return True
    tints = ("StencilDiffuseColor", "StencilDiffuseColor2", "StencilDiffuseColor3")
    return desc.number("StencilTintOverride") == 1 and all(desc.colour_parameter(k) == WHITE for k in tints)


def _opaque_images(desc: MaterialDesc, context: BuildContext) -> bool:
    if (
        desc.no_draw or desc.alpha_mode != "opaque" or desc.opacity != 1 or desc.alpha_test
        or desc.stencil or ("STENCIL_MAP" in desc.gen_mask and not _separate_pattern(desc))
        or desc.emission or desc.glow or desc.emissive != BLACK
    ):
        return False
    return all(
        slot.texture and slot.usage != "stencil" and not slot.u_oscillator and not is_atlas(slot)
        and (context.loadable is None or context.loadable(slot.texture))
        for slot in desc.textures
    )


def accepts_solid_colour(desc: MaterialDesc, context: BuildContext, spec: GraphSpec) -> bool:
    """Requires an opaque, image-driven finish with its declared layers available."""
    if (
        desc.shader.casefold() not in {"hardsurface", "illum"} or not _opaque_images(desc, context)
        or spec.family != "surface" or spec.alpha_mode != "opaque"
        or not spec.linked("bsdf", "Base Color") or spec.linked("bsdf", "Alpha")
        or spec.node("bsdf").inputs.get("Alpha", 1.0) != 1
    ):
        return False
    sources = [desc]
    for layer in desc.layers:
        source = context.materials.get(layer.material)
        if not source or source.shader.casefold() != "layer" or source.layers or not _opaque_images(source, context):
            return False
        sources.append(source)
    images = {node.texture for node in spec.nodes if node.texture}
    return any(
        slot.texture in images and slot.usage in {"diffuse", "specular", "detail"}
        for source in sources for slot in source.textures
    )
