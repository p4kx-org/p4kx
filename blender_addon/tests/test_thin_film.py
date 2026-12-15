# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Tests the Blender preview of palette-tinted thin films on glass."""

from __future__ import annotations

import pytest

from p4kx_importer.graph_spec import GraphSpec, Ref
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import WHITE, Palette, PaletteColours, parse_materials
from synthetic_materials import FILM_FLAGS, slot, thin_film

GREEN = (0.020, 0.087, 0.021)


def glass(*, tint=GREEN, strength=1, film=1, **fields) -> GraphSpec:
    entry = PaletteColours(WHITE, WHITE, 128.0)
    palette = Palette("p0001", "Paint", entry, entry, entry, tint) if tint else None
    raw = thin_film(strength, film)
    raw.update(fields)
    materials = parse_materials([raw], [])
    return build_graph(materials["x0001"], BuildContext(materials, palette, {"t0001": "opacity"}))


def test_thin_film_uses_the_same_vertex_for_tinted_reflection_and_coverage() -> None:
    graph = glass()
    assert graph.alpha_mode == "blend"
    assert graph.linked("output", "Surface") == Ref("bsdf", "BSDF")
    assert graph.node("bsdf").inputs.get("Transmission Weight", 0.0) == 0.0
    colour = graph.linked("bsdf", "Base Color")
    alpha = graph.linked("bsdf", "Alpha")
    assert colour and alpha
    (vertex,) = [node for node in graph.nodes if node.kind == "ShaderNodeVertexColor"]
    assert graph.node(colour.key).props["blend_type"] == "MULTIPLY"
    assert graph.node(colour.key).inputs["B"] == pytest.approx(GREEN)
    assert graph.linked(colour.key, "A") == Ref(vertex.key, "Color")
    assert graph.node(alpha.key).props["operation"] == "MULTIPLY"
    assert graph.linked(alpha.key, 0) == Ref(vertex.key, "Alpha")
    assert graph.node(alpha.key).inputs[1] == pytest.approx(0.3)


@pytest.mark.parametrize(
    "fields",
    [
        *({"gen_mask": [f for f in FILM_FLAGS if f != missing]} for missing in FILM_FLAGS),
        {"gen_mask": FILM_FLAGS + ["REFRACTION"]},
        {"palette": None},
        {"tint": None},
        {"tint": WHITE},
        {"strength": 0},
        {"film": 0},
        {"reads_vertex_colours": False},
        {"opacity": 0.5},
        {"alpha_test": 0.1},
        {"textures": [slot("TexSlot1", "diffuse", "t0001")]},
    ],
)
def test_glass_outside_the_tinted_film_case_keeps_its_transmission(fields) -> None:
    graph = glass(**fields)
    assert graph.node("bsdf").inputs["Transmission Weight"] == 1.0
    assert "ShaderNodeBsdfTransparent" in graph.kinds()
    assert graph.linked("bsdf", "Alpha") is None
