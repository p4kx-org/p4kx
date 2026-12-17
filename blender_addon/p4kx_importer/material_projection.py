# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Artwork for animated projections with reflection disabled."""

from collections.abc import Mapping
from enum import Enum

from .material_model import BLACK, WHITE, MaterialDesc, TextureSlot

_STRIP_OSCILLATOR_TYPE = 2
_MAX_FLOAT32 = float.fromhex("0x1.fffffep+127")


class Projection(Enum):
    """Authored motion of a non-reflecting projection."""

    BUTTON = "pulse animation"
    STRIP = "UV animation"


def _image(slot: TextureSlot, texture_alpha: Mapping[str, str], alpha: str) -> bool:
    path = slot.file.strip()
    return bool(path and not path.startswith("$") and slot.texture and texture_alpha.get(slot.texture) == alpha)


def _pulse(desc: MaterialDesc, texture_alpha: Mapping[str, str]) -> bool:
    if (
        len(desc.textures) != 2 or desc.gen_mask != {"PULSEGRADIENT"} or desc.two_sided
        or desc.emissive != BLACK or desc.number("SpecularIntensity") != 0.0
    ):
        return False
    secondary = desc.slot("other")
    return (
        secondary is not None and secondary.slot.casefold() == "texslot9"
        and _image(secondary, texture_alpha, "none")
        and all((desc.number(key) or 0.0) > 0 for key in ("PulseAlpha", "PulseMultiplier", "PulseSpeed"))
    )


def _strip(desc: MaterialDesc, image: TextureSlot) -> bool:
    motion = image.u_oscillator
    return (
        len(desc.textures) == 1 and not desc.gen_mask
        and desc.specular == BLACK and desc.emissive == WHITE and desc.glow > 0.0
        and motion is not None and motion.kind == _STRIP_OSCILLATOR_TYPE and motion.rate > 0.0 and motion.amplitude > 0.0
        and all(desc.number(key) == 0.0 for key in ("DeformStrength", "FrameBlendAmplitude", "FrameBlendSpeed"))
        and desc.number("StaticAlphaTileScale") == 1.0 and desc.number("Contrast") == 1.0
    )


def strip_speed(projection: Projection | None, desc: MaterialDesc) -> float | None:
    """Returns the constant U offset per second in tiled image coordinates."""
    if projection is not Projection.STRIP:
        return None
    image = desc.textures[0]
    motion = image.u_oscillator
    if motion is None or not motion.isolated:
        return None
    speed = motion.rate * motion.amplitude * image.tiling[0]
    return speed if 0.0 < abs(speed) <= _MAX_FLOAT32 else None


def artwork_projection(
    desc: MaterialDesc, usable: MaterialDesc, texture_alpha: Mapping[str, str],
) -> Projection | None:
    """Recognizes a non-reflecting projection only when all authored inputs are available."""
    shader = desc.shader.casefold()
    if (
        shader not in ("uimesh", "vfx_transparent") or desc.no_draw
        or desc.stated_vertex_colours is not False or desc.palette or desc.layers or desc.stencil
        or desc.emission or desc.alpha_mode != "blend" or desc.alpha_test != 0.0
        or not 0.0 < desc.opacity < 1.0 or len(desc.textures) != len(usable.textures)
    ):
        return None
    image = desc.slot("diffuse")
    if image is None or image.slot.casefold() != "texslot1" or not _image(image, texture_alpha, "opacity"):
        return None
    if shader == "uimesh":
        return Projection.BUTTON if _pulse(desc, texture_alpha) else None
    return Projection.STRIP if _strip(desc, image) else None
