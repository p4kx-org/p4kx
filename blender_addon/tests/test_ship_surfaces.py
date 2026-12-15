# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Static surfaces, macro shading and vertex paint in imported ship packages."""

import pytest

from p4kx_importer.material_graph import BuildContext, build_graph, transparent_surface
from p4kx_importer.material_model import WHITE, Palette, PaletteColours, parse_materials
from synthetic_materials import description, layer, slot


def graph(shader, *, alpha=None, **fields):
    materials = parse_materials(
        [description("x0001", shader, **fields), description("x0002", "Layer")], []
    )
    return build_graph(materials["x0001"], BuildContext(materials, None, alpha or {}))


@pytest.mark.parametrize("vertex", [False, True])
def test_macro_occlusion_multiplies_the_painted_layer(vertex):
    tint = (0.02, 0.04, 0.06)
    spec = graph(
        "HardSurface",
        gen_mask=["MACRO_AO_MAP"],
        specular=[1.0] * 3,
        reads_vertex_colours=vertex,
        layers=[layer("Paint", "x0002", tint_colour=list(tint))],
        textures=[slot("TexSlot1", "diffuse", "t0001")],
    )
    mix = spec.node(spec.linked("bsdf", "Base Color").key)
    assert mix.props["blend_type"] == "MULTIPLY"
    assert mix.inputs["A"] == tint
    assert spec.node(spec.linked(mix.key, "B").key).texture == "t0001"
    assert spec.node("bsdf").inputs["Metallic"] == 0.0


@pytest.mark.parametrize(
    ("name", "value", "expected"),
    [
        ("MacroTiling", "4", 4.0),
        ("macroTILING", " 0.5 ", 0.5),
        ("MacroTiling", "8192", 4096.0),
        ("MacroTiling", "1", 1.0),
        ("MacroTiling", "0", 1.0),
        ("MacroTiling", "-2", 1.0),
        ("MacroTiling", "NaN", 1.0),
        ("MacroTiling", "inf", 1.0),
        ("MacroTiling", "invalid", 1.0),
        ("UVTiling", "4", 1.0),
    ],
)
def test_macro_occlusion_scales_both_uv_axes_for_valid_parameters(name, value, expected):
    spec = graph(
        "HardSurface",
        gen_mask=["MACRO_AO_MAP"],
        layers=[layer("Paint", "x0002")],
        textures=[slot("TexSlot1", "diffuse", "t0001")],
        parameters=[{"name": name, "value": value}],
    )
    mix = spec.node(spec.linked("bsdf", "Base Color").key)
    image = spec.linked(mix.key, "B")
    mapping = spec.linked(image.key, "Vector")
    if expected == 1.0:
        assert mapping is None
    else:
        assert spec.node(mapping.key).inputs["Scale"] == (expected, expected, 1.0)


def test_macro_scale_is_independent_of_layer_uvs_and_preserves_the_slot_transform():
    modifier = {
        "name": "TexMod",
        "attributes": [{"name": "TileU", "value": "2"}, {"name": "OffsetV", "value": "0.5"}],
    }
    parent = description(
        "x0001",
        "HardSurface",
        gen_mask=["MACRO_AO_MAP"],
        parameters=[{"name": "MacroTiling", "value": "4"}, {"name": "MACROTILING", "value": "3"}],
        layers=[layer("Paint", "x0002", uv_tiling=7.0)],
        textures=[slot("TexSlot1", "diffuse", "t0001", elements=[modifier])],
    )
    paint = description("x0002", "Layer", textures=[slot("TexSlot1", "diffuse", "t0001")])
    materials = parse_materials([parent, paint], [])
    spec = build_graph(materials["x0001"], BuildContext(materials, None, {}))
    mix = spec.node(spec.linked("bsdf", "Base Color").key)
    macro = spec.linked(mix.key, "B")
    mapping = spec.node(spec.linked(macro.key, "Vector").key)
    assert mapping.inputs["Scale"] == (8.0, 4.0, 1.0)
    assert mapping.inputs["Location"] == (0.0, 0.5, 0.0)
    assert [node.inputs["Scale"] for node in spec.nodes if node.kind == "ShaderNodeMapping"] == [
        (7.0, 7.0, 1.0),
        (8.0, 4.0, 1.0),
    ]


@pytest.mark.parametrize(("shader", "flags"), [("HardSurface", []), ("Illum", ["MACRO_AO_MAP"])])
def test_macro_parameter_only_applies_to_hard_surface_macro_maps(shader, flags):
    spec = graph(
        shader,
        gen_mask=flags,
        parameters=[{"name": "MacroTiling", "value": "4"}],
        layers=[layer("Paint", "x0002")],
        textures=[slot("TexSlot1", "diffuse", "t0001")],
    )
    assert "ShaderNodeMapping" not in spec.kinds()


def test_missing_layer_with_no_remaining_weight_samples_the_parent_map_once():
    spec = graph(
        "HardSurface",
        gen_mask=["MACRO_AO_MAP"],
        layers=[layer("Missing", "x0003"), layer("Wear", "x0002")],
        reads_vertex_colours=False,
        parameters=[{"name": "WearBlendBase", "value": "0"}],
        textures=[slot("TexSlot1", "diffuse", "t0001")],
    )
    assert spec.node(spec.linked("bsdf", "Base Color").key).texture == "t0001"


def test_unit_palette_uses_the_two_texture_maps_as_measured_values():
    unit = PaletteColours(WHITE, WHITE, 128.0)
    palette = Palette("p0001", "test", unit, unit, unit, WHITE)
    textures = [slot("TexSlot1", "diffuse", "t0001"), slot("TexSlot6", "specular", "t0002")]
    materials = parse_materials(
        [
            description("x0001", "HardSurface", layers=[layer("Paint", "x0002", palette="primary")]),
            description("x0002", "Layer", textures=textures),
        ],
        [],
    )
    spec = build_graph(materials["x0001"], BuildContext(materials, palette, {}))
    mix = spec.node(spec.linked("bsdf", "Base Color").key)
    assert spec.node(spec.linked(mix.key, "A").key).texture == "t0001"
    assert spec.node(spec.linked(mix.key, "B").key).texture == "t0002"
    assert spec.linked("bsdf", "Metallic") == spec.linked(mix.key, "Factor")


def test_vertex_tint_is_not_a_layer_weight_or_an_implicit_default():
    for reads in (False, None, True):
        spec = graph(
            "Illum",
            reads_vertex_colours=reads,
            gen_mask=["VERTCOLORS"],
            textures=[slot("TexSlot1", "diffuse", "t0001")],
        )
        assert ("ShaderNodeVertexColor" in spec.kinds()) == (reads is True)
        if reads:
            mix = spec.node(spec.linked("bsdf", "Base Color").key)
            assert mix.props["blend_type"] == "MULTIPLY"
            assert spec.node(spec.linked(mix.key, "B").key).texture == "t0001"


def test_monitor_uses_its_picture_instead_of_white_reflectance():
    picture = slot("TexSlot1", "diffuse", "t0001")
    tint = (0.43415368,) * 3
    spec = graph("Monitor", diffuse=list(tint), specular=list(WHITE), textures=[picture])
    assert not spec.warnings
    assert spec.node("bsdf").inputs["Metallic"] == 0.0
    mix = spec.node(spec.linked("bsdf", "Base Color").key)
    assert mix.props["blend_type"] == "MULTIPLY"
    assert mix.inputs["B"] == tint
    assert spec.node(spec.linked(mix.key, "A").key).texture == "t0001"


def test_monitor_preserves_the_picture_alpha_and_authored_glow():
    picture = slot("TexSlot1", "diffuse", "t0001")
    spec = graph(
        "Monitor", textures=[picture], specular=list(WHITE), gen_mask=["PIXELIZE"],
        alpha={"t0001": "opacity"}, alpha_mode="blend", opacity=0.99,
        glow=0.04, emissive=list(WHITE),
    )
    assert spec.node(spec.linked("bsdf", "Base Color").key).texture == "t0001"
    assert spec.linked("bsdf", "Alpha")
    assert spec.node("bsdf").inputs["Emission Strength"] == 0.04


def test_monitor_requires_one_static_picture():
    picture = slot("TexSlot1", "diffuse", "t0001")
    for textures in (
        [], [slot("TexSlot1", "diffuse", None, file="$RenderToTexture")],
        [slot("TexSlot2", "diffuse", "t0001")], [picture, picture],
    ):
        spec = graph("Monitor", textures=textures)
        assert spec.warnings
    desc = description("x0001", "Monitor", textures=[picture])
    materials = parse_materials([desc], [])
    spec = build_graph(materials["x0001"], BuildContext(materials, None, {}, lambda _: False))
    assert spec.warnings


def test_display_uses_its_background_only_without_a_static_picture():
    fields = {"parameters": [{"name": "BackColour", "value": "0.01,0.02,0.03"}]}
    target = slot("TexSlot9", "other", None, file="$RenderToTexture")
    spec = graph("DisplayScreen", textures=[target], **fields)
    assert spec.node("bsdf").inputs["Base Color"] == (0.01, 0.02, 0.03)
    static = graph("DisplayScreen", textures=[slot("TexSlot9", "other", "t0001")], **fields)
    assert static.node("bsdf").inputs["Base Color"] == (1.0, 1.0, 1.0)
    painted = graph("DisplayScreen", diffuse=[0.35] * 3, **fields)
    assert painted.node("bsdf").inputs["Base Color"] == (0.35,) * 3


def test_static_overlay_has_no_opaque_surface():
    spec = transparent_surface()
    assert spec.alpha_mode == "blend"
    assert spec.properties["p4kx_family"] == "nodraw"
    assert spec.node(spec.linked("output", "Surface").key).kind == "ShaderNodeBsdfTransparent"


def test_runtime_projection_and_clipped_effect_are_transparent():
    target = slot("TexSlot9", "other", None, file="$RenderToTexture")
    assert "ShaderNodeBsdfTransparent" in graph("UIPlane", textures=[target]).kinds()
    assert "ShaderNodeBsdfPrincipled" in graph("UIPlane").kinds()
    assert "ShaderNodeBsdfTransparent" in graph("VFX_Transparent", opacity=0.1, alpha_test=0.3).kinds()
    assert "ShaderNodeBsdfPrincipled" in graph("VFX_Transparent", opacity=0.3, alpha_test=0.3).kinds()


def test_masked_decal_needs_real_coverage():
    fields = dict(gen_mask=["DECAL", "DECAL_OPACITY_MAP"], alpha_mode="mask", alpha_test=0.5)
    assert "ShaderNodeBsdfTransparent" in graph("Illum", **fields).kinds()
    image = slot("TexSlot1", "diffuse", "t0001")
    spec = graph("Illum", textures=[image], alpha={"t0001": "opacity"}, **fields)
    assert spec.linked("bsdf", "Alpha")
    assert "ShaderNodeBsdfPrincipled" in graph("Illum", gen_mask=["DECAL"]).kinds()


def test_masked_mesh_decal_cannot_draw_a_normal_map_without_the_base_image():
    fields = dict(alpha_mode="mask", alpha_test=0.3)
    normal = slot("TexSlot2", "normal", "t0002")
    missing = slot("TexSlot1", "diffuse", None)
    hidden = graph("MeshDecal", textures=[missing, normal], **fields)
    assert "ShaderNodeBsdfTransparent" in hidden.kinds()
    opaque = slot("TexSlot1", "diffuse", "t0001")
    visible = graph("MeshDecal", textures=[opaque, normal], **fields)
    assert "ShaderNodeBsdfPrincipled" in visible.kinds()
    mask = slot("TexSlot6", "mask", "t0006")
    assert graph("MeshDecal", textures=[missing, normal, mask], **fields).linked("bsdf", "Alpha")


def test_blended_relief_needs_a_mask_without_hiding_the_specular_surface():
    flags = ["NORMAL_MAP", "DECAL", "PARALLAX_OCCLUSION_MAPPING"]
    diffuse = slot("TexSlot1", "diffuse", "t0001")
    height = slot("TexSlot8", "displacement", "t0002")
    fields = dict(
        diffuse=[0.0] * 3, specular=[1.0] * 3, alpha_mode="mask", alpha_test=0.01,
        textures=[diffuse, height],
    )
    hidden = graph("Illum", gen_mask=flags, **fields)
    assert "ShaderNodeBsdfTransparent" in hidden.kinds()
    overlay = graph("Illum", gen_mask=flags, alpha={"t0001": "opacity"}, **fields)
    assert overlay.linked("bsdf", "Alpha")
    panel = graph("Illum", gen_mask=[*flags, "SPECULAR_MAP"], **fields)
    assert "ShaderNodeBsdfPrincipled" in panel.kinds()
