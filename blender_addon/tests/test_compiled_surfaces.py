# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Verify independent paint channels and filtered hair coverage."""

from dataclasses import replace

import pytest

from p4kx_importer.compiled import _strand_surface
from p4kx_importer.compiled.material import _palette, _parts
from p4kx_importer.compiled.shader_graph import VECTOR, GraphInput, Op, Ref, ShaderGraph
from p4kx_importer.material_model import Palette, PaletteColours


def test_paint_channels_keep_independent_colours_and_unit_gloss():
    rgb = ((1, 0, 0), (0, 1, 0), (0, 0, 1))
    entries = [PaletteColours(colour, colour[::-1], gloss) for colour, gloss in zip(rgb, (0, 128, 255))]
    paint = Palette("p0001", "Paint", *entries, (0.25, 0.5, 0.8), rgb)

    def read(part, index):
        return _palette(paint, GraphInput("paint", "palette_entry", part=part, entry=index))

    for i, entry in enumerate(entries, start=1):
        assert read("diffuse", i) == entry.tint
        assert read("specular", i) == entry.specular
        assert read("gloss", i) == pytest.approx(entry.glossiness / 255)
        assert read("decal", i) == entry.tint
    assert read("glass", None) == paint.glass
    assert "decal" not in _parts(replace(paint, decal=None))["primary"]
    assert _parts(None) is None


def test_strands_keep_authored_colour_and_raw_red_coverage_without_affecting_glass():
    uv = Ref("input", "uv")
    opacity = Op("mask", "sample_level", (uv, Ref("float", 2)), "OpacityMap")
    dye = GraphInput("MatDifColor", "parameter", VECTOR)
    graph = ShaderGraph(13, "", "", "HairPBR", "", (dye,), (), (opacity,), "hair",
                        {"discard": Ref("float", 1), "albedo": Ref(VECTOR, (0, 0, 0))})
    adapted = _strand_surface(graph)
    sample, channel = adapted.ops
    assert sample.op == "sample" and sample.args == (uv,)
    assert channel.op == "separate" and channel.args == (Ref("op", "mask", "color"),)
    assert adapted.outputs == {"alpha": Ref("op", channel.id, "x"), "albedo": Ref("input", "MatDifColor")}
    for family in ("HairPBR", "GlassPBR"):
        glass = replace(graph, family=family, lighting_type="glass")
        assert _strand_surface(glass) is glass
    assert "discard" in graph.outputs
