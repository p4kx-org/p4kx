# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Recognition of animated Ping surfaces with two noise and gradient pairs."""

from .material_model import MaterialDesc
from .material_surface import plain_opaque

_NOISE = "textures/defaults/white_noise.tif"
_GRADIENT = "textures/gradients/black-white.tif"
_INPUTS = {
    "texslot1": ("diffuse", _NOISE),
    "texslot3": ("other", _GRADIENT),
    "texslot4": ("other", _NOISE),
    "texslot11": ("other", _GRADIENT),
}


def is_animated_ping(desc: MaterialDesc) -> bool:
    """Recognizes a Ping whose images drive animation rather than surface colour."""
    if (
        desc.shader.casefold() != "ping" or not plain_opaque(desc)
        or len(desc.textures) != len(_INPUTS)
    ):
        return False
    inputs = {
        slot.slot.casefold(): (slot.usage, slot.file.replace("\\", "/").casefold())
        for slot in desc.textures
    }
    if inputs != _INPUTS:
        return False
    speed = desc.number("NoiseSpeed0")
    return speed is not None and speed > 0 and speed == desc.number("NoiseSpeed1") and all(
        (desc.number(name) or 0.0) > 0
        for name in ("NoiseOctave0", "NoiseOctave1", "RimWeight", "IntersectionWeight")
    )
