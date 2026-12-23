# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Metering of a linear premultiplied render."""

import math
from array import array

import pytest

from p4kx_importer.exposure import stops


def test_transparent_unlit_or_invalid_samples_have_no_exposure():
    assert stops([1, 1, 1, 0, 0, 0, 0, 1, math.nan, 0, 0, 1, 1, 1, 1, math.inf]) is None


@pytest.mark.parametrize("tail", [[1], [1, 2], [1, 2, 3]])
def test_incomplete_pixel_is_rejected(tail):
    with pytest.raises(ValueError):
        stops(array("f", [1, 1, 1, 1] + tail))


def test_empty_buffer_and_repeated_rgba_samples():
    assert stops(array("f")) is None
    samples = array("f", [0.25, 0.125, 0.5, 1, 0, 0, 0, 0])
    assert stops(samples * 100) == pytest.approx(-0.076117550334)


@pytest.mark.parametrize("red, expected", [(0.967, -0.149359737834), (0.968, -0.222601925334)])
def test_red_luminance_straddles_histogram_bins_99_and_100(red, expected):
    assert stops(array("f", [red, 0, 0, 1])) == pytest.approx(expected)


def test_coverage_does_not_change_brightness():
    assert stops([0.25, 0.25, 0.25, 0.5]) == pytest.approx(stops([0.5, 0.5, 0.5, 1]))


def test_meter_trims_highlights_and_lifts_dark_subjects():
    grey = [0.18, 0.18, 0.18, 1]
    assert stops(grey * 99 + [500, 500, 500, 1]) == pytest.approx(stops(grey))
    assert stops(grey) > stops([1, 1, 1, 1])
