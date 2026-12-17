# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Diffuse alpha and cutout thresholds on Illum panel decals."""

import pytest

from p4kx_importer.material_graph import BuildContext, build_graph
from p4kx_importer.material_model import parse_materials
from synthetic_materials import description, layer, slot


def panel(*, minimum=0.25, alpha="opacity", missing=None, factor="0.5", **changes):
    fields = dict(
        gen_mask=["DECAL", "DECAL_OPACITY_MAP", "VERTCOLORS", "USE_DAMAGE_MAP"],
        alpha_mode="blend",
        textures=[slot("TexSlot1", "diffuse", "t0001")],
        parameters=[
            {"name": "DecalDiffuseOpacity", "value": factor},
            {"name": "DecalAlphaMult", "value": "0.5"},
        ],
    )
    fields.update(changes)
    materials = parse_materials([description("x0001", "Illum", **fields)], [])
    context = BuildContext(
        materials, None, {"t0001": alpha}, loadable=lambda key: key != missing,
        minimum_alpha={"t0001": minimum}.get,
    )
    return build_graph(materials["x0001"], context)


@pytest.mark.parametrize(("opacity", "scale"), [(1.0, 0.5), (0.5, 0.25), (2.0, 0.5)])
@pytest.mark.parametrize("factor", ["0.5", "0.5,0.2,0.1"])
def test_blended_panel_uses_diffuse_alpha_and_one_authored_factor(opacity, scale, factor):
    spec = panel(opacity=opacity, factor=factor)
    assert spec.alpha_mode == "blend"
    output = spec.linked("bsdf", "Alpha")
    assert spec.node(output.key).props["operation"] == "MULTIPLY"
    assert spec.node(output.key).inputs[1] == pytest.approx(scale)
    image = spec.linked(output.key, 0)
    assert image.socket == "Alpha" and spec.node(image.key).texture == "t0001"


@pytest.mark.parametrize("fields", [
    {"minimum": None}, {"minimum": 1.0}, {"missing": "t0001"},
    {"alpha": "none"}, {"alpha": "smoothness"},
    {"textures": [slot("TexSlot1", "diffuse", None)]},
])
def test_unusable_decal_coverage_cannot_cover_the_panel(fields):
    assert "ShaderNodeBsdfTransparent" in panel(**fields).kinds()


@pytest.mark.parametrize("fields", [
    {"gen_mask": ["DECAL"]}, {"gen_mask": ["DECAL_OPACITY_MAP"]},
    {"gen_mask": ["DECAL", "DECAL_OPACITY_MAP", "SPECULAR_MAP"]},
    {"glow": 0.1}, {"emissive": [0.2, 0.0, 0.0]},
    {"factor": "1.1"}, {"parameters": []},
    {"layers": [layer("Primary", "x0002")]},
    {"textures": [slot("TexSlot1", "diffuse", "t0001"), slot("TexSlot2", "normal", "t0002")]},
])
def test_other_blended_surfaces_keep_the_unscaled_texture_alpha(fields):
    spec = panel(**fields)
    image = spec.linked("bsdf", "Alpha")
    assert image.socket == "Alpha" and spec.node(image.key).texture == "t0001"


def atlas(*, specular="surface/mark_spec.tif", **changes):
    fields = dict(
        gen_mask=["NORMAL_MAP", "SPECULAR_MAP", "USE_DAMAGE_MAP", "VERTCOLORS", "DECAL_OPACITY_MAP"],
        textures=[
            slot("TexSlot2", "normal", "t0002", file="surface/mark_ddna.tif"),
            slot("TexSlot1", "diffuse", "t0001", file="Surface/mark_DIFF.tif"),
            slot("TexSlot4", "specular", "t0004", file=specular),
        ],
        opacity=0.75,
        parameters=[],
    )
    fields.update(changes)
    return panel(**fields)


def test_illum_atlas_preserves_continuous_alpha_and_hides_only_invalid_coverage():
    spec = atlas()
    output = spec.linked("bsdf", "Alpha")
    assert spec.node(output.key).inputs[1] == 0.75
    image = spec.linked(output.key, 0)
    assert image.socket == "Alpha" and spec.node(image.key).texture == "t0001"
    for fields in ({"minimum": 1.0}, {"alpha": "none"}, {"missing": "t0001"}):
        assert "ShaderNodeBsdfTransparent" in atlas(**fields).kinds()


@pytest.mark.parametrize("fields", [
    {"specular": "other/mark_spec.tif"}, {"specular": "surface/panel_spec.tif"},
    {"specular": "surface/mark_mask.tif"}, {"specular": "$mark_spec.tif"},
    {"opacity": 1.0}, {"palette": "primary"}, {"glow": 1.0}, {"emissive": [0.2, 0.0, 0.0]},
    {"parameters": [{"name": "DecalDiffuseOpacity", "value": "0.5"}]},
    {"parameters": [{"name": "DecalAlphaMult", "value": "1"}]},
])
def test_unrelated_maps_and_emissive_or_tinted_surfaces_stay_drawn(fields):
    assert "ShaderNodeBsdfPrincipled" in atlas(minimum=1.0, **fields).kinds()


def paired_panel(*, normal="panel/mark_ddna.tif", **changes):
    fields = dict(
        gen_mask=["DECAL", "DECAL_OPACITY_MAP", "NORMAL_MAP"],
        textures=[
            slot("TexSlot2", "normal", "t0002", file=normal),
            slot("TexSlot1", "diffuse", "t0001", file="Panel/Mark_DIFF.tif"),
        ],
    )
    fields.update(changes)
    return panel(**fields)


@pytest.mark.parametrize("flags", [[], ["VERTCOLORS", "USE_DAMAGE_MAP"]])
def test_paired_panel_uses_its_diffuse_alpha_even_if_the_normal_is_unavailable(flags):
    spec = paired_panel(
        gen_mask=["DECAL", "DECAL_OPACITY_MAP", "NORMAL_MAP", *flags],
        missing="t0002",
        opacity=0.5,
    )
    output = spec.linked("bsdf", "Alpha")
    assert spec.node(output.key).inputs[1] == 0.25
    image = spec.linked(output.key, 0)
    assert image.socket == "Alpha" and spec.node(image.key).texture == "t0001"
    assert "ShaderNodeBsdfTransparent" in paired_panel(minimum=1.0).kinds()


@pytest.mark.parametrize("fields", [
    {"normal": "other/mark_ddna.tif"}, {"normal": "panel/other_ddna.tif"},
    {"normal": "panel/mark_spec.tif"}, {"normal": "$engine"},
    {"palette": "secondary"}, {"factor": "1.1"}, {"glow": 0.1},
    {"emissive": [0.0, 0.0, 0.2]}, {"layers": [layer("Primary", "x0002")]},
])
def test_other_paired_panels_keep_their_coverage(fields):
    assert "ShaderNodeBsdfPrincipled" in paired_panel(minimum=1.0, **fields).kinds()


def test_continuous_exclusions_do_not_change_tested_alpha():
    fields = dict(alpha_mode="mask", alpha_test=0.5, glow=0.5)
    assert panel(**fields).alpha_mode == "blend"
    assert paired_panel(**fields).alpha_mode == "mask"


def masked_stain(**changes):
    fields = dict(
        gen_mask=["USE_DAMAGE_MAP", "VERTCOLORS", "DECAL"],
        alpha_mode="mask", alpha_test=0.01, opacity=0.05,
        specular=[0.0, 0.0, 0.0],
        textures=[slot("TexSlot1", "diffuse", "t0001", file="surface/mark_diff.tif")],
    )
    fields.update(changes)
    return panel(**fields)


def test_masked_stain_scales_only_surviving_texels():
    spec = masked_stain(minimum=0.0)
    assert spec.alpha_mode == "blend"
    output = spec.linked("bsdf", "Alpha")
    assert spec.node(output.key).inputs[1] == pytest.approx(0.025)
    coverage = spec.linked(output.key, 0)
    assert spec.node(coverage.key).props["operation"] == "MULTIPLY"
    assert "ShaderNodeBsdfTransparent" in masked_stain(missing="t0001").kinds()


@pytest.mark.parametrize("fields", [
    {"gen_mask": ["DECAL", "USE_DAMAGE_MAP"]},
    {"opacity": 1.0}, {"alpha_test": 0.06}, {"glow": 0.1},
    {"specular": [0.0, 0.1, 0.0]}, {"palette": "primary"}, {"parameters": []},
    {"textures": [slot("TexSlot1", "diffuse", "t0001", file="$overlay_diff.tif")]},
    {"textures": [slot("TexSlot1", "diffuse", "t0001", file="mark_ddna.tif")]},
])
def test_other_stain_masks_keep_binary_coverage(fields):
    assert masked_stain(**fields).alpha_mode == "mask"


def masked_pair(**changes):
    fields = dict(
        alpha_mode="mask", alpha_test=0.5, diffuse=[0.0, 0.0, 0.0],
        gen_mask=["NORMAL_MAP", "USE_DAMAGE_MAP", "VERTCOLORS", "DECAL"],
    )
    fields.update(changes)
    return paired_panel(**fields)


@pytest.mark.parametrize(("threshold", "factor"), [(0.5, "0.5"), (1.0, "1")])
def test_dark_paired_decal_scales_surviving_texels_without_replacing_the_cutout(threshold, factor):
    spec = masked_pair(alpha_test=threshold, factor=factor, opacity=0.5, missing="t0002")
    assert spec.alpha_mode == "blend"
    scale = spec.linked("bsdf", "Alpha")
    assert spec.node(scale.key).props["operation"] == "MULTIPLY"
    assert spec.node(scale.key).inputs[1] == 0.5 * float(factor)
    coverage = spec.linked(scale.key, 0)
    assert spec.node(coverage.key).props["operation"] == "MULTIPLY"
    image = spec.linked(coverage.key, 0)
    assert image.socket == "Alpha" and spec.node(image.key).texture == "t0001"
    cutout = spec.linked(coverage.key, 1)
    assert spec.node(cutout.key).props["operation"] == "SUBTRACT"
    below = spec.linked(cutout.key, 1)
    assert spec.node(below.key).props["operation"] == "LESS_THAN"
    assert spec.node(below.key).inputs[1] == threshold
    assert spec.linked(below.key, 0) == image


@pytest.mark.parametrize("fields", [
    {"minimum": None}, {"minimum": 0.5}, {"minimum": 1.0},
    {"missing": "t0001"}, {"alpha": "none"}, {"alpha": "smoothness"},
    {"textures": [
        slot("TexSlot1", "diffuse", None, file="panel/mark_diff.tif"),
        slot("TexSlot2", "normal", "t0002", file="panel/mark_ddna.tif"),
    ]},
])
def test_dark_paired_decal_needs_real_diffuse_coverage(fields):
    assert "ShaderNodeBsdfTransparent" in masked_pair(**fields).kinds()


@pytest.mark.parametrize("fields", [
    {"gen_mask": ["NORMAL_MAP", "USE_DAMAGE_MAP", "DECAL"]},
    {"gen_mask": ["NORMAL_MAP", "USE_DAMAGE_MAP", "VERTCOLORS", "DECAL", "SPECULAR_MAP"]},
    {"alpha_test": 0.0}, {"alpha_test": 1.1}, {"diffuse": [0.0, 0.01, 0.0]},
    {"normal": "other/mark_ddna.tif"}, {"normal": "panel/mark_spec.tif"},
    {"palette": "primary"}, {"glow": 0.1}, {"emissive": [0.0, 0.0, 0.1]},
    {"layers": [layer("Primary", "x0002")]}, {"factor": "1.1"}, {"parameters": []},
])
def test_other_paired_masks_keep_binary_coverage(fields):
    spec = masked_pair(minimum=1.0, **fields)
    assert spec.alpha_mode == "mask"
    assert spec.node(spec.linked("bsdf", "Alpha").key).props["operation"] == "SUBTRACT"
