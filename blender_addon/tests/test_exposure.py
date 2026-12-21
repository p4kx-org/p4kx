# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Metering of a linear premultiplied render."""

import math

import pytest

from p4kx_importer.exposure import stops


def test_transparent_unlit_or_invalid_samples_have_no_exposure():
    assert stops([1, 1, 1, 0, 0, 0, 0, 1, math.nan, 0, 0, 1, 1, 1, 1, math.inf]) is None


def test_coverage_does_not_change_brightness():
    assert stops([0.25, 0.25, 0.25, 0.5]) == pytest.approx(stops([0.5, 0.5, 0.5, 1]))


def test_meter_trims_highlights_and_lifts_dark_subjects():
    grey = [0.18, 0.18, 0.18, 1]
    assert stops(grey * 99 + [500, 500, 500, 1]) == pytest.approx(stops(grey))
    assert stops(grey) > stops([1, 1, 1, 1])
