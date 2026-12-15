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


def minimum_alpha(image: bpy.types.Image) -> float | None:
    """Returns the lowest decoded opacity, reading only the alpha channel of the buffer."""
    pixels = rgba_pixels(image)
    if pixels is None:
        return None
    return min(memoryview(pixels)[3::4])
