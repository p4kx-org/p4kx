# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Tests static emission from exact authored inputs, independent of dynamic Glow controls."""

from __future__ import annotations

import pytest

from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import parse_materials
from synthetic_materials import description, layer, slot


def test_explicit_emittance_texture_is_tinted_once_and_keeps_surface_opacity() -> None:
    authored = _material()
    warnings: list[str] = []
    parsed = parse_materials([authored], warnings)
    graph = build_graph(parsed["x0001"], BuildContext(parsed, None, {"t0002": "none"}))
    bsdf = next(node for node in graph.nodes if node.kind == "ShaderNodeBsdfPrincipled")
    assert bsdf.inputs["Emission Strength"] == 2.0
    assert bsdf.inputs["Alpha"] == 0.45
    assert not warnings
    image = next(node for node in graph.nodes if node.texture == "t0002")
    multiply = next(node for node in graph.nodes if node.props.get("blend_type") == "MULTIPLY")
    assert multiply.inputs["B"] == (0.2, 0.4, 0.8)
    assert multiply.inputs["Factor"] == 1.0
    assert multiply.props.get("clamp_result") is not True
    assert graph.linked(bsdf.key, "Emission Color").key == multiply.key
    assert graph.linked(multiply.key, "A").key == image.key


def test_bad_or_unreadable_preview_retains_authored_flat_emission() -> None:
    authored = _material()
    authored["emission_source"]["preview"]["strength"] = float("inf")
    parsed = parse_materials([authored], [])
    graph = build_graph(parsed["x0001"], BuildContext(parsed, None, {}))
    bsdf = next(node for node in graph.nodes if node.kind == "ShaderNodeBsdfPrincipled")
    assert bsdf.inputs["Emission Color"] == (0.2, 0.4, 0.8)
    authored = _material()
    parsed = parse_materials([authored], [])
    graph = build_graph(parsed["x0001"], BuildContext(parsed, None, {}, loadable=lambda _: False))
    bsdf = next(node for node in graph.nodes if node.kind == "ShaderNodeBsdfPrincipled")
    assert bsdf.inputs["Emission Color"] == (0.2, 0.4, 0.8)


@pytest.mark.parametrize("loaded", [True, False])
def test_macro_emission_uses_its_own_tiling_and_never_floods_the_panel(loaded):
    authored = _material()
    authored.update(
        shader="HardSurface", gen_mask=["MACRO_EMISSIVE_MAP"],
        layers=[layer("Paint", "x0002")],
        textures=[slot("TexSlot14", "other", "t0002")],
        parameters=[{"name": "EmissiveTiling", "value": "2"}, {"name": "MacroTiling", "value": "4"}],
    )
    authored["emission_source"]["preview"]["slot"] = "TexSlot14"
    parsed = parse_materials([authored, description("x0002", "Layer")], [])
    graph = build_graph(parsed["x0001"], BuildContext(parsed, None, {}, loadable=lambda _: loaded))
    bsdf = next(node for node in graph.nodes if node.kind == "ShaderNodeBsdfPrincipled")
    if loaded:
        image = next(node for node in graph.nodes if node.texture == "t0002")
        mapping = graph.linked(image.key, "Vector")
        assert graph.node(mapping.key).inputs["Scale"] == (2.0, 2.0, 1.0)
        assert bsdf.inputs["Emission Strength"] == 2.0
    else:
        assert graph.linked(bsdf.key, "Emission Color") is None
        assert bsdf.inputs.get("Emission Strength", 0.0) == 0.0


def _material() -> dict:
    return description(
        "x0001", "Illum", opacity=0.45, alpha_mode="blend", emissive=[0.2, 0.4, 0.8], glow=2.0,
        textures=[slot("Emittance", "other", "t0002")],
        emission_source={
            "source_complete": True,
            "emittance_requested": True,
            "preview": {"slot": "Emittance", "file": "other.dds", "tint": [0.2, 0.4, 0.8], "strength": 2.0},
        },
    )


def _display(*, shader="DisplayScreen", loadable=None, **fields):
    authored = description(
        "x0001",
        shader,
        gen_mask=["EMISSIVE_MAP"],
        parameters=[{"name": "BackColour", "value": "0.01,0.02,0.03"}],
        textures=[slot("TexSlot9", "other", "t0002")],
        emissive=[0.2, 0.4, 0.8],
        glow=0.1,
    )
    authored.update(fields)
    parsed = parse_materials([authored], [])
    return build_graph(parsed["x0001"], BuildContext(parsed, None, {}, loadable=loadable))


def _inactive_plastic(*, normal=False, control="0", **changes):
    inputs = dict(
        surface_type="plastic_thin", reads_vertex_colours=False, glow=0.72,
        emissive=[0.0] * 3, specular=[0.0] * 3, diffuse=[0.11443538, 0.36625263, 0.4793202],
        gen_mask=["EMISSIVE_MAP", "CRACKS"],
        parameters=[
            {"name": "BackColour", "value": "0.01,0.01,0.01"},
            {"name": "EmissiveOpacity", "value": control},
        ],
    )
    if normal:
        inputs.update(
            textures=[slot("TexSlot2", "normal", "t0001")],
            gen_mask=["NORMAL_MAP", "EMISSIVE_REFLECTION"],
            diffuse=[0.006512091] * 3, specular=[0.01228649] * 3,
        )
    inputs.update(changes)
    return _display(**inputs)


@pytest.mark.parametrize("flags", [["EMISSIVE_MAP"], ["EMISSIVE_MAP", "CRACKS"]])
def test_unlit_plastic_motif_has_only_its_paint(flags):
    graph = _inactive_plastic(gen_mask=flags)
    assert graph.family == "surface" and not graph.warnings
    assert "ShaderNodeTexImage" not in graph.kinds()
    inputs = graph.node("bsdf").inputs
    assert inputs["Base Color"] == (0.11443538, 0.36625263, 0.4793202)
    assert inputs["Specular IOR Level"] == 0.0
    assert "Emission Strength" not in inputs


def test_unlit_plastic_screen_keeps_normal_map_and_authored_reflection():
    graph = _inactive_plastic(normal=True)
    assert graph.family == "surface" and not graph.warnings
    assert graph.linked("bsdf", "Normal") is not None
    inputs = graph.node("bsdf").inputs
    assert inputs["Base Color"] == (0.006512091,) * 3
    assert inputs["Specular IOR Level"] == pytest.approx(0.01228649 * 12.5)
    assert "Emission Strength" not in inputs


@pytest.mark.parametrize("normal", [True, False])
@pytest.mark.parametrize("change", [
    {"control": "1"}, {"control": "0,0,0"}, {"control": None},
    {"opacity": 0.5}, {"alpha_test": 0.2}, {"two_sided": True},
    {"surface_type": "glass_thin"}, {"emissive": [0.1] * 3}, {"palette": "primary"},
    {"parameters": [{"name": "EmissiveOpacity", "value": "0"}]},
    {"reads_vertex_colours": True}, {"gen_mask": ["EMISSIVE_MAP", "NORMAL_MAP"]},
    {"textures": [slot("TexSlot9", "other", None, file="$Other")]},
    {"textures": [slot("TexSlot9", "other", "t0001"), slot("TexSlot9", "other", "t0002")]},
])
def test_unconfirmed_display_does_not_get_a_plastic_reflection(normal, change):
    spec = _inactive_plastic(normal=normal, **change)
    assert "Specular IOR Level" not in spec.node("bsdf").inputs


@pytest.mark.parametrize("change", [
    {"diffuse": [0.08] * 3}, {"specular": [0.02] * 3},
    {"normal": True, "diffuse": [0.2] * 3},
    {"normal": True, "specular": [0.02, 0.02, 0.04]},
    {"normal": True, "specular": [0.06] * 3},
])
def test_unlit_display_requires_its_own_tint_and_reflectance(change):
    assert "Specular IOR Level" not in _inactive_plastic(**change).node("bsdf").inputs


def test_display_uses_only_the_motif_for_emission_and_keeps_its_background():
    graph = _display()
    bsdf = graph.node("bsdf")
    assert bsdf.inputs["Base Color"] == (0.01, 0.02, 0.03)
    assert bsdf.inputs["Emission Strength"] == 0.1
    tint = graph.node(graph.linked("bsdf", "Emission Color").key)
    assert tint.props["blend_type"] == "MULTIPLY"
    assert tint.inputs["B"] == (0.2, 0.4, 0.8)
    assert graph.node(graph.linked(tint.key, "A").key).texture == "t0002"


def test_white_emission_does_not_whiten_the_display_background():
    graph = _display(emissive=[1.0] * 3)
    assert graph.node("bsdf").inputs["Base Color"] == (0.01, 0.02, 0.03)
    assert graph.node(graph.linked("bsdf", "Emission Color").key).texture == "t0002"


@pytest.mark.parametrize(
    "fields",
    [
        {"glow": 0.0},
        {"emissive": [0.0] * 3},
        {"textures": [slot("TexSlot9", "other", None)]},
        {"loadable": lambda _: False},
    ],
)
def test_inactive_or_missing_display_motif_keeps_only_the_background(fields):
    graph = _display(**fields)
    inputs = graph.node("bsdf").inputs
    assert inputs["Base Color"] == (0.01, 0.02, 0.03)
    assert "Emission Strength" not in inputs
    assert "Emission Color" not in inputs
    assert graph.linked("bsdf", "Emission Color") is None


@pytest.mark.parametrize(
    "fields",
    [
        {"shader": "Illum"},
        {"gen_mask": ["EMISSIVE_REFLECTION"]},
        {"parameters": [{"name": "BackColour", "value": "nan,0.1,0.2"}]},
        {"palette": "primary"},
        {"layers": [layer("Paint", "x0002")]},
        {"textures": [slot("TexSlot9", "other", "t0002")] * 2},
        {"textures": [slot("TexSlot9", "other", "t0002", file="$Placeholder")]},
    ],
)
def test_only_unpainted_displays_with_one_identified_motif_use_the_map(fields):
    graph = _display(**fields)
    inputs = graph.node("bsdf").inputs
    assert inputs["Base Color"] == (1.0,) * 3
    assert inputs["Emission Color"] == (0.2, 0.4, 0.8)
    assert graph.linked("bsdf", "Emission Color") is None


@pytest.mark.parametrize("file", ["", "$RenderToTexture"])
def test_display_background_requires_an_unambiguous_placeholder(file: str) -> None:
    target = slot("TexSlot9", "other", None, file=file)
    single = _display(textures=[target])
    assert single.node("bsdf").inputs["Base Color"] == (0.01, 0.02, 0.03)
    duplicate = _display(textures=[target, slot("texslot9", "other", None, file=file)])
    assert duplicate.node("bsdf").inputs["Base Color"] == (1.0,) * 3
    assert duplicate.node("bsdf").inputs["Emission Color"] == (0.2, 0.4, 0.8)
    assert duplicate.linked("bsdf", "Emission Color") is None


def test_display_motif_preserves_diffuse_paint_and_maps():
    paint = (0.11443538, 0.36625263, 0.4793202)
    painted = _display(diffuse=list(paint), emissive=[0.0] * 3)
    assert painted.node("bsdf").inputs["Base Color"] == paint
    mapped = _display(
        textures=[slot("TexSlot1", "diffuse", "t0001"), slot("TexSlot9", "other", "t0002")]
    )
    assert mapped.node(mapped.linked("bsdf", "Base Color").key).texture == "t0001"
    assert mapped.linked("bsdf", "Emission Color") is None
