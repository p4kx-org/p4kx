# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 Diogo Trindade
# SPDX-FileCopyrightText: 2026 the P4KX contributors

from __future__ import annotations

import math

import numpy as np


def mip_count(width: int, height: int) -> int:
    """The number of levels below level 0, down to one texel on the long side."""
    return int(math.floor(math.log2(max(width, height))))


def box_mips(pixels: np.ndarray) -> list[np.ndarray]:
    """Levels 1 to ``mip_count`` of ``pixels`` (height x width x channels).

    A side of one texel stays one texel. A side with an odd count drops its last
    row or column, as a floor division of the size does."""
    levels = []
    level = np.asarray(pixels, dtype=np.float32)
    for _ in range(mip_count(level.shape[1], level.shape[0])):
        height, width = level.shape[:2]
        if height > 1:
            level = 0.5 * (level[0 : height // 2 * 2 : 2] + level[1 : height // 2 * 2 : 2])
        if width > 1:
            level = 0.5 * (level[:, 0 : width // 2 * 2 : 2] + level[:, 1 : width // 2 * 2 : 2])
        levels.append(level)
    return levels


def footprint_to_image_level(footprint: float, width: int) -> float:
    """The level of an image ``width`` texels wide for a footprint level (no clamp)."""
    return footprint + math.log2(width)
