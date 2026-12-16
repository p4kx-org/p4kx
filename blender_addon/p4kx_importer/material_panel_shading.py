# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Resolves the detail and occlusion shared by the paint graph and Solid view."""

from __future__ import annotations

from dataclasses import dataclass

from .material_model import MaterialDesc, TextureSlot
from .material_panel import inactive_wear, opaque_primary, paired_palette, panel_slots
from .material_surface import BuildContext, DEFAULT_DETAIL_STRENGTH, metal_share
from .material_tiles import is_atlas


@dataclass(frozen=True, slots=True)
class PanelShading:
    """Parent shading applied after the detail overlay on the colour tile."""

    occlusion: TextureSlot | None = None
    detail_strength: float = DEFAULT_DETAIL_STRENGTH


_PLAIN = PanelShading()
_MACRO = {("texslot1", "occlusion"), ("texslot3", "normal")}
_PAINT = {("texslot1", "diffuse"), ("texslot2", "normal"), ("texslot6", "specular"), ("texslot7", "detail")}


def _single_paint(desc: MaterialDesc, context: BuildContext, source: MaterialDesc) -> bool:
    if (
        desc.stated_vertex_colours is not False or desc.layer_shares != (1.0,)
        or desc.palette != desc.layers[0].palette or not context.palette
        or "WEAR_LAYER" in desc.gen_mask or "MACRO_HEIGHT_MAP" in desc.gen_mask
        or not panel_slots(desc, context, _MACRO)
    ):
        return False
    entry = context.palette.entry(desc.palette)
    if not entry or metal_share(entry.specular) != 0:
        return False
    layout = _PAINT
    if "PARALLAX_OCCLUSION_MAPPING" in desc.gen_mask:
        layout = layout | {("texslot3", "displacement")}
    return panel_slots(source, context, layout)


def panel_shading(desc: MaterialDesc, context: BuildContext) -> PanelShading:
    """Checks the complete authored panel before unavailable inputs are filtered out."""
    if not {"MACRO_AO_MAP", "MACRO_NORMAL_MAP"} <= desc.gen_mask:
        return _PLAIN
    ao = desc.slot("occlusion")
    if not ao or context.texture_alpha.get(ao.texture) != "none" or is_atlas(ao):
        return _PLAIN
    primary = opaque_primary(desc, context)
    if not primary:
        return _PLAIN
    if paired_palette(desc, context, primary):
        if "MACRO_HEIGHT_MAP" not in desc.gen_mask:
            if all(desc.layer_shares) and panel_slots(desc, context, _MACRO):
                return PanelShading(ao)
            return _PLAIN
        if not inactive_wear(desc, context) or not panel_slots(
            desc, context, _MACRO | {("texslot6", "displacement")}
        ):
            return _PLAIN
    elif len(desc.layers) != 1 or not _single_paint(desc, context, primary):
        return _PLAIN
    strength = primary.number("DetailDiffuse")
    if (
        {"USE_SPECULAR_MAPS", "USE_DETAIL_MAPS"} <= desc.gen_mask
        and strength is not None and 0 <= strength <= 1
        and (detail := context.usable(primary).slot("detail")) and detail.slot.casefold() == "texslot7"
    ):
        return PanelShading(ao, strength)
    return PanelShading(ao) if len(desc.layers) == 2 else _PLAIN
