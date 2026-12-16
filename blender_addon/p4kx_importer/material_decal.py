# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Recognizes Illum decals whose authored opacity scales the diffuse alpha."""

from __future__ import annotations

from .material_model import BLACK, MaterialDesc

_DECAL = frozenset({"DECAL", "DECAL_OPACITY_MAP"})
_NORMAL_DECAL = _DECAL | {"NORMAL_MAP"}
_OPTIONAL = frozenset({"VERTCOLORS", "USE_DAMAGE_MAP"})
_STAIN = _OPTIONAL | {"DECAL"}
_DARK_PAIR = _STAIN | {"NORMAL_MAP"}
_ATLAS = frozenset({"NORMAL_MAP", "SPECULAR_MAP", "USE_DAMAGE_MAP", "VERTCOLORS", "DECAL_OPACITY_MAP"})
_DIFFUSE = {"texslot1": "diff"}
_PAIR_MAPS = {**_DIFFUSE, "texslot2": "ddna"}
_ATLAS_MAPS = {**_PAIR_MAPS, "texslot4": "spec"}


def _matching_maps(desc: MaterialDesc, roles: dict[str, str]) -> bool:
    """Requires exactly the named maps with a common file stem including the directory."""
    if len(desc.textures) != len(roles):
        return False
    files = {slot.slot.lower(): slot.file.strip() for slot in desc.textures}
    stem = None
    for slot, expected in roles.items():
        path, _, extension = files.get(slot, "").rpartition(".")
        base, _, suffix = path.rpartition("_")
        if not base or base.startswith("$") or not extension or suffix.lower() != expected:
            return False
        key = base.lower()
        if stem is not None and stem != key:
            return False
        stem = key
    return True


def _continuous_decal(desc: MaterialDesc) -> bool:
    """Recognizes a colour-only decal or its paired diffuse and normal maps."""
    flags = desc.gen_mask - _OPTIONAL
    if flags == _NORMAL_DECAL:
        return not desc.palette and _matching_maps(desc, _PAIR_MAPS)
    if flags != _DECAL or len(desc.textures) != 1:
        return False
    image = desc.textures[0]
    path = image.file.strip()
    return image.usage == "diffuse" and bool(path) and not path.startswith("$")


def _masked_decal(desc: MaterialDesc) -> bool:
    """Recognizes a colour-only cutout or a dark paired decal with no separate opacity map."""
    if desc.gen_mask - _OPTIONAL == _DECAL:
        return len(desc.textures) == 1
    if desc.gen_mask == _STAIN:
        return (
            desc.alpha_test < desc.opacity < 1.0 and desc.specular == BLACK
            and desc.glow == 0.0 and desc.emissive == BLACK and not desc.palette
            and _matching_maps(desc, _DIFFUSE)
        )
    return (
        desc.gen_mask == _DARK_PAIR and desc.diffuse == BLACK
        and desc.glow == 0.0 and desc.emissive == BLACK and not desc.palette
        and _matching_maps(desc, _PAIR_MAPS)
    )


def illum_decal_opacity(desc: MaterialDesc) -> float | None:
    """Returns the multiplier applied to a decal's own diffuse alpha, preserving cutout thresholds."""
    if desc.shader.casefold() != "illum" or desc.layers:
        return None
    if desc.alpha_mode == "blend" and desc.alpha_test == 0.0:
        if desc.glow != 0.0 or desc.emissive != BLACK:
            return None
        if desc.gen_mask == _ATLAS:
            if (
                not 0.0 < desc.opacity < 1.0 or desc.palette or not _matching_maps(desc, _ATLAS_MAPS)
                or any(name.lower() in {"decaldiffuseopacity", "decalalphamult"} for name in desc.parameters)
            ):
                return None
            return desc.opacity
        if not _continuous_decal(desc):
            return None
    elif desc.alpha_mode != "mask" or not 0.0 < desc.alpha_test <= 1.0 or not _masked_decal(desc):
        return None
    scale = desc.first_component("DecalDiffuseOpacity")
    if scale is None or not 0.0 < scale <= 1.0:
        return None
    return scale * min(max(desc.opacity, 0.0), 1.0)
