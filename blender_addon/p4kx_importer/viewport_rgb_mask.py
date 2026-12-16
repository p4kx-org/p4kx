# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Validates the colour of a masked Illum surface whose diffuse image is RGB only."""

from .glb_material_slots import TileTint, ViewportFactor
from .graph_spec import GraphSpec
from .material_model import BLACK, WHITE, MaterialDesc
from .material_surface import METAL_FROM, BuildContext
from .material_tiles import is_atlas, opaque_tile
from .viewport_colour import detail_base, tinted_image
from .viewport_samples import BaseCoat

_SLOTS = {"texslot1": "diffuse", "texslot2": "normal", "texslot4": "specular", "texslot6": "detail"}


def rgb_mask_tint(desc: MaterialDesc, context: BuildContext) -> TileTint | None:
    """Requires an unpainted dielectric finish with complete static images."""
    if (
        desc.shader.casefold() != "illum" or desc.alpha_mode != "mask" or desc.opacity != 1
        or not 0 < desc.alpha_test <= 1 or desc.stated_vertex_colours is not False
        or desc.no_draw or desc.palette or desc.layers or desc.stencil or desc.diffuse == WHITE
        or desc.emission or desc.glow or desc.emissive != BLACK
        or not {"SPECULAR_MAP", "NORMAL_MAP"} <= desc.gen_mask
        or not desc.gen_mask <= {"SPECULAR_MAP", "NORMAL_MAP", "VERTCOLORS", "USE_DAMAGE_MAP"}
        or not all(0 <= channel < METAL_FROM for channel in desc.specular)
        or len(desc.textures) != len(_SLOTS) or not opaque_tile(desc.slot("diffuse"), context)
    ):
        return None
    slots = context.usable(desc).textures
    if {s.slot.casefold(): s.usage for s in slots} != _SLOTS:
        return None
    if any(not s.texture or s.u_oscillator or is_atlas(s) for s in slots):
        return None
    return TileTint(desc.diffuse, 0.0, desc.alpha_test)


def rgb_mask_paint(
    desc: MaterialDesc, context: BuildContext, spec: GraphSpec, factor: ViewportFactor,
) -> BaseCoat | None:
    """Traces the dielectric input through the red detail overlay to the tinted image."""
    tint = rgb_mask_tint(desc, context)
    output = spec.linked("bsdf", "Base Color")
    if (
        not tint or tint.colour != factor.colour or tint.uv_cutoff != factor.uv_cutoff
        or factor.alpha_mode != "mask" or factor.alpha != 1 or not factor.complete_uv
        or spec.family != "surface" or spec.alpha_mode != "mask" or not output or output.socket != "Result"
        or spec.linked("bsdf", "Alpha") or spec.node("bsdf").inputs.get("Alpha", 1.0) != 1
    ):
        return None
    mix = spec.node(output.key)
    base = spec.linked(mix.key, "A")
    reflection = spec.linked(mix.key, "B")
    metallic = spec.linked("bsdf", "Metallic")
    if (
        mix.kind != "ShaderNodeMix" or mix.props.get("blend_type") != "MIX"
        or not metallic or spec.linked(mix.key, "Factor") != metallic
        or not base or base.socket != "Result" or not reflection or reflection.socket != "Result"
        or not tinted_image(spec, spec.node(reflection.key), desc.slot("specular"), desc.specular)
    ):
        return None
    tile, detail = desc.slot("diffuse"), desc.slot("detail")
    source = detail_base(spec, spec.node(base.key), detail, slot="texslot6")
    if not source or not tinted_image(spec, source, tile, desc.diffuse):
        return None
    return BaseCoat(desc.diffuse, tile, BLACK, None, 1.0, detail=detail)
