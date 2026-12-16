# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Reads Blender image data for static material sampling."""

from __future__ import annotations

from array import array
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    import bpy


def rgba_pixels(image: bpy.types.Image) -> array[float] | None:
    """Returns the complete RGBA buffer when the image has decoded at its stated size."""
    width, height = image.size
    if not width or not height or len(image.pixels) != 4 * width * height:
        return None
    # RNA copies the complete image even for a slice.
    pixels = array("f", [0.0]) * len(image.pixels)
    image.pixels.foreach_get(pixels)
    return pixels


def has_unused_detail_red(image: bpy.types.Image) -> bool:
    """Checks for a saturated colour channel beside two signed detail channels."""
    if image.is_float or image.colorspace_settings.name != "Non-Color":
        return False
    pixels = rgba_pixels(image)
    if pixels is None:
        return False
    # Block compression can lower a saturated byte by one code.
    peak = False
    low_g = high_g = low_a = high_a = False
    for i in range(0, len(pixels), 4):
        red, green, alpha = pixels[i], pixels[i + 1], pixels[i + 3]
        if not (254 / 255 <= red <= 1 and 0 <= green <= 1 and 0 <= alpha <= 1):
            return False
        peak |= red == 1
        low_g |= green < 0.5
        high_g |= green > 0.5
        low_a |= alpha < 0.5
        high_a |= alpha > 0.5
    return peak and low_g and high_g and low_a and high_a


def minimum_alpha(image: bpy.types.Image) -> float | None:
    """Returns the lowest decoded opacity, reading only the alpha channel of the buffer."""
    pixels = rgba_pixels(image)
    if pixels is None:
        return None
    return min(memoryview(pixels)[3::4])
