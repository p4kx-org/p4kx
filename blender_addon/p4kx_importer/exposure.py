# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 Diogo Trindade
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Estimate a settled exposure from linear, premultiplied RGBA samples."""

from __future__ import annotations

import math

_BINS = 256
_LOW = -14
_STEP = (16 - _LOW) / _BINS
_TRIM = 0.01
_COMPENSATION = (-4.5, -3.7, -1.0, 0.5, 2.0)
_EV_INTERVAL = 4
_GREY = 0.18


def stops(pixels) -> float | None:
    """Return Blender exposure stops, ignoring the transparent backdrop and outliers."""
    histogram = [0.0] * _BINS
    samples = iter(pixels)
    for r, g, b, alpha in zip(samples, samples, samples, samples, strict=True):
        if not math.isfinite(alpha) or alpha <= 0:
            continue
        luminance = (0.2126 * r + 0.7152 * g + 0.0722 * b) / alpha
        if not math.isfinite(luminance) or luminance <= 0:
            continue
        bucket = math.floor((math.log2(luminance) - _LOW) / _STEP)
        histogram[max(0, min(bucket, _BINS - 1))] += alpha
    total = sum(histogram)
    if not total:
        return None
    tail = total * _TRIM
    cumulative = weighted = 0.0
    for i, weight in enumerate(histogram):
        start = max(cumulative, tail)
        cumulative += weight
        kept = max(0.0, min(cumulative, total - tail) - start)
        weighted += kept * (_LOW + (i + 0.5) * _STEP)
    level = weighted / (total - 2 * tail)
    ev = (level + math.log2(8000)) / _EV_INTERVAL
    i = max(0, min(math.floor(ev), len(_COMPENSATION) - 2))
    bias = _COMPENSATION[i] + (ev - i) * (_COMPENSATION[i + 1] - _COMPENSATION[i])
    return math.log2(_GREY) - level + bias
