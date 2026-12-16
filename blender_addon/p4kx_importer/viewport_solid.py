# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Validates the colour sources of a packaged Solid swatch."""

from __future__ import annotations

from .graph_spec import GraphSpec
from .material_model import BLACK, MaterialDesc
from .material_surface import BuildContext
from .material_tiles import is_atlas


def _opaque_images(desc: MaterialDesc, context: BuildContext) -> bool:
    if (
        desc.no_draw or desc.alpha_mode != "opaque" or desc.opacity != 1 or desc.alpha_test
        or desc.stencil or "STENCIL_MAP" in desc.gen_mask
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
