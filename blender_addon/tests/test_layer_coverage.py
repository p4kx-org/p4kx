# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Checks cutout coverage from an opaque layer's diffuse image."""

import pytest

from p4kx_importer.graph_spec import Ref
from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import parse_materials
from synthetic_materials import description, layer, slot


WEAR_FLAGS = ["PARALLAX_OCCLUSION_MAPPING", "WEAR_LAYER"]


def cutout(
    *, parent="HardSurface", child="Layer", name="Primary", threshold=0.9, mode="mask",
    tiling=1.0, meaning="opacity", own=(), extra=(), layers=(), missing=(), tile="TexSlot1",
    shares=None, flags=(), macro_alpha="none", **fields,
):
    modifier = {"name": "TexMod", "attributes": [
        {"name": "TileU", "value": "3"}, {"name": "TileV", "value": "2"},
        {"name": "OffsetU", "value": "0.25"}, {"name": "OffsetV", "value": "-0.5"},
    ]}
    diffuse = slot(tile, "diffuse", "t0002", elements=[modifier])
    primary = layer(name, "x0002", uv_tiling=tiling)
    materials = parse_materials([
        description(
            "x0001", parent, alpha_mode=mode, alpha_test=threshold, textures=list(own),
            gen_mask=list(flags), layers=[primary, *layers], layer_shares=shares, **fields,
        ),
        description("x0002", child, textures=[diffuse, *extra]),
        description("x0003", "Layer", textures=[slot("TexSlot1", "diffuse", "t0003")]),
    ], [])
    alpha = {"t0002": meaning, "t0003": "opacity"}
    if macro_alpha is not None:
        alpha["t0001"] = macro_alpha
    context = BuildContext(materials, None, alpha, lambda texture: texture not in missing)
    return build_graph(materials["x0001"], context)


def cutout_source(graph, threshold):
    assert graph.alpha_mode == "mask"
    test = graph.linked("bsdf", "Alpha")
    assert test is not None
    assert graph.node(test.key).props["operation"] == "SUBTRACT"
    assert graph.node(test.key).inputs[0] == 1.0
    below = graph.linked(test.key, 1)
    assert graph.node(below.key).props["operation"] == "LESS_THAN"
    assert graph.node(below.key).inputs[1] == threshold
    return graph.linked(below.key, 0)


@pytest.mark.parametrize(("threshold", "tiling"), [(0.9, 1.0), (0.26, 2.0), (1.0, 1.0)])
def test_primary_cutout_reuses_the_diffuse_uv_transform_and_authored_threshold(threshold, tiling):
    graph = cutout(threshold=threshold, tiling=tiling, shares=[1.0], own=[slot("TexSlot14", "other", "t0001")])
    source = cutout_source(graph, threshold)
    image = graph.linked("bsdf", "Base Color")
    assert image.socket == "Color"
    assert graph.node(image.key).texture == "t0002"
    assert source == Ref(image.key, "Alpha")
    mapping = graph.node(graph.linked(image.key, "Vector").key)
    assert graph.linked(mapping.key, "Vector").socket == "UV"
    assert mapping.inputs["Scale"] == (3.0 * tiling, 2.0 * tiling, 1.0)
    assert mapping.inputs["Location"] == (0.25, -0.5, 0.0)


@pytest.mark.parametrize("fields", [
    {"parent": "Illum"}, {"child": "Illum"}, {"name": "Wear"}, {"mode": "blend"},
    {"mode": "opaque"}, {"threshold": 0.0}, {"threshold": 1.1}, {"tile": "TexSlot2"},
    {"meaning": "smoothness"}, {"missing": ["t0002"]}, {"shares": [0.0]},
    {"layers": [layer("Secondary", "x0003")]}, {"flags": ["STENCIL_MAP"]},
    {"extra": [slot("TexSlot1", "diffuse", "t0003")]},
    {"own": [slot("TexSlot1", "diffuse", "t0001")]},
    {"own": [slot("TexSlot7", "blend", "t0001")]},
    {"own": [slot("TexSlot7", "mask", "t0001")], "missing": ["t0001"]},
    {"own": [slot("TexSlot7", "stencil", None)]},
])
def test_unrelated_or_ambiguous_surfaces_leave_layer_alpha_unused(fields):
    graph = cutout(**fields)
    assert graph.linked("bsdf", "Alpha") is None


@pytest.mark.parametrize("usage", ["diffuse", "mask", "stencil"])
def test_parent_coverage_has_priority(usage):
    graph = cutout(own=[slot("TexSlot1", usage, "t0003")])
    source = cutout_source(graph, 0.9)
    if usage != "diffuse":
        source = graph.linked(source.key, "Color")
    assert graph.node(source.key).texture == "t0003"


def wear_cutout(**fields):
    options = dict(
        flags=WEAR_FLAGS, shares=[1.0, 0.0],
        layers=[layer("Wear", "x0003")], tiling=3.0, threshold=0.25,
        reads_vertex_colours=True, parameters=[{"name": "WearBlendBase", "value": "0"}],
    )
    options.update(fields)
    return cutout(**options)


def test_disabled_vertex_wear_uses_the_primary_cutout_and_its_own_tiling():
    graph = wear_cutout()
    alpha = graph.linked("bsdf", "Alpha")
    assert alpha is not None
    below = graph.linked(alpha.key, 1)
    assert graph.node(below.key).inputs[1] == 0.25
    diffuse = graph.linked(below.key, 0)
    assert diffuse.socket == "Alpha"
    assert graph.node(diffuse.key).texture == "t0002"
    assert graph.node(graph.linked(diffuse.key, "Vector").key).inputs["Scale"] == (9.0, 6.0, 1.0)


@pytest.mark.parametrize(("meaning", "expected"), [("none", True), ("smoothness", False), (None, False)])
def test_only_a_macro_map_without_alpha_allows_the_primary_cutout(meaning, expected):
    graph = wear_cutout(
        flags=[*WEAR_FLAGS, "MACRO_AO_MAP"],
        own=[slot("TexSlot1", "diffuse", "t0001")],
        macro_alpha=meaning,
    )
    alpha = graph.linked("bsdf", "Alpha")
    assert (alpha is not None) is expected
    if expected:
        below = graph.linked(alpha.key, 1)
        assert graph.node(graph.linked(below.key, 0).key).texture == "t0002"


@pytest.mark.parametrize("fields", [
    {"shares": None}, {"shares": [0.8, 0.2]}, {"parameters": []},
    {"parameters": [{"name": "WearBlendBase", "value": "0.01"}]},
    {"layers": [layer("Wear", "x0004")]}, {"layers": [layer("Secondary", "x0003")]},
    {"flags": ["WEAR_LAYER"]}, {"flags": ["PARALLAX_OCCLUSION_MAPPING"]},
    {"flags": [*WEAR_FLAGS, "STENCIL_MAP"]}, {"opacity": 0.9},
    {"own": [slot("TexSlot1", "diffuse", "t0001")]},
    {"own": [slot("TexSlot7", "mask", "t0001")], "missing": ["t0001"]},
    {"flags": [*WEAR_FLAGS, "MACRO_AO_MAP"], "own": [slot("TexSlot2", "diffuse", "t0001")]},
    {"flags": [*WEAR_FLAGS, "MACRO_AO_MAP"], "own": [slot("TexSlot1", "diffuse", "t0001")],
     "missing": ["t0001"]},
    {"flags": [*WEAR_FLAGS, "MACRO_AO_MAP"],
     "own": [slot("TexSlot1", "diffuse", "t0001"), slot("TexSlot7", "blend", "t0003")]},
    {"meaning": "none"}, {"meaning": "smoothness"}, {"missing": ["t0002"]},
])
def test_unproven_primary_coverage_keeps_layer_alpha_unused(fields):
    assert wear_cutout(**fields).linked("bsdf", "Alpha") is None


def test_a_macro_map_with_its_own_opacity_takes_priority():
    graph = wear_cutout(
        flags=[*WEAR_FLAGS, "MACRO_AO_MAP"],
        own=[slot("TexSlot1", "diffuse", "t0003")],
    )
    source = cutout_source(graph, 0.25)
    assert graph.node(source.key).texture == "t0003"
