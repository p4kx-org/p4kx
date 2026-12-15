# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks the distinction between HardSurface stencils and layer masks."""

from __future__ import annotations

import pytest

from p4kx_importer.graph_groups import LAYER_BLEND
from p4kx_importer.graph_spec import GraphSpec
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import parse_materials
from synthetic_materials import description, layer, slot

STENCIL = slot("TexSlot7", "mask", "t0007")
BREAKUP = slot("TexSlot8", "mask", "t0008")
PAINT = (0.023, 0.029, 0.031)


def surface(*, shader="HardSurface", uv2=1, **fields) -> GraphSpec:
    raw = description(
        "x0001",
        shader,
        gen_mask=["STENCIL_MAP", "VERTCOLORS", "WEAR_LAYER"],
        textures=[STENCIL],
        layers=[layer("Primary", "x0002"), layer("Wear", "x0003")],
        layer_shares=[1.0, 0.0],
        reads_vertex_colours=False,
        parameters=[
            {"name": "WearBlendBase", "value": "0"},
            {"name": "UseUV2ForStencil", "value": str(uv2)},
            {"name": "StencilTiling", "value": "10"},
            {"name": "StencilBreakupTiling", "value": "3"},
        ],
    )
    raw.update(fields)
    materials = parse_materials(
        [raw, description("x0002", "Layer", diffuse=list(PAINT)), description("x0003", "Layer")], []
    )
    desc = materials["x0001"]
    graph = build_graph(desc, BuildContext(materials, None, {}))
    assert desc.textures[0].texture == "t0007"
    return graph


@pytest.mark.parametrize("uv2", [0, 1])
def test_stencil_cannot_replace_zero_wear_with_bare_metal(uv2: int) -> None:
    graph = surface(uv2=uv2)
    assert graph.node("bsdf").inputs["Base Color"] == pytest.approx(PAINT)
    assert "ShaderNodeTexImage" not in graph.kinds()
    assert "ShaderNodeVertexColor" not in graph.kinds()
    assert LAYER_BLEND not in graph.groups()


def test_stencil_breakup_does_not_replace_authored_layer_shares() -> None:
    graph = surface(textures=[STENCIL, BREAKUP], layer_shares=[0.8, 0.2])
    (mix,) = [node for node in graph.nodes if node.group == LAYER_BLEND]
    assert mix.inputs["Factor"] == pytest.approx(0.2)
    assert "ShaderNodeTexImage" not in graph.kinds()


def test_legacy_mask_does_not_imply_vertex_colours() -> None:
    graph = surface(reads_vertex_colours=None, layer_shares=None)
    assert graph.node("bsdf").inputs["Base Color"] == pytest.approx(PAINT)
    assert "ShaderNodeVertexColor" not in graph.kinds()


@pytest.mark.parametrize("usage", ["blend", "mask"])
def test_explicit_layer_channels_remain_available(usage: str) -> None:
    graph = surface(textures=[STENCIL, BREAKUP, slot("TexSlot12", usage, "t0012")])
    assert LAYER_BLEND in graph.groups()
    assert {node.texture for node in graph.nodes if node.texture} == {"t0012"}


@pytest.mark.parametrize("fields", [{"gen_mask": ["OTHER_STENCIL_MAP"]}, {"shader": "Illum"}])
def test_ordinary_mask_still_controls_the_layer_blend(fields) -> None:
    graph = surface(**fields)
    assert LAYER_BLEND in graph.groups()
    assert {node.texture for node in graph.nodes if node.texture} == {"t0007"}
