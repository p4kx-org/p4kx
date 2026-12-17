# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""The shader families, the build context and the surface a node graph is made of (ADR-0100)."""

from __future__ import annotations

from collections.abc import Callable, Mapping
from dataclasses import dataclass, field
from typing import NamedTuple

from .graph_spec import GraphBuilder, Ref
from .material_model import BLACK, WHITE, Colour, Layer, MaterialDesc, Palette, PaletteColours, TextureSlot

SURFACE_SHADERS = frozenset({"hardsurface", "illum", "layerblend", "layerblend_v2", "layer", "simple"})
GLASS_SHADERS = frozenset({"glasspbr"})
DECAL_SHADERS = frozenset({"meshdecal"})
HOLOGRAM_SHADERS = frozenset({"hologram", "hologramcig"})
NODRAW_SHADERS = frozenset({"nodraw", "nodraw_proxy", "proxy"})
DARK_DIFFUSE = 0.2
DEFAULT_DETAIL_STRENGTH = 0.5
MAX_BLENDED_LAYERS = 4
MASKED_LAYERS = 4
TINT_PALETTE_DECAL = "$TintPaletteDecal"
# The least total weight of the decal colours, so that a texel with no mask divides by a number.
DECAL_WEIGHT_FLOOR = 1e-6
# Generation-mask flag: the vertex colours tint the material.
PER_VERTEX_TINT = "PER_VERTEX_TINT"
# Name Blender's glTF importer gives the attribute of COLOR_0.
GLTF_COLOUR_ATTRIBUTE = "Color"
# Share of the Principled BSDF (reflection, refraction) in glass; the rest is the tinted transparent
# surface that EEVEE shows the scene through. 0.15 keeps clear glass as it looked when measured
# for ADR-0258: low enough to see the scene behind it, high enough to keep the reflections.
GLASS_BSDF_SHARE = 0.15
# Shader parameter: how far the palette's glass colour tints the glass (0 = clear, 1 = full).
TINT_STRENGTH = "GlassTintStrength"
MAX_PROPERTIES = 64
METAL_FROM = 0.15
METAL_TO = 0.5
SPECULAR_LEVEL_PER_F0 = 12.5
PARAM_PREFIX = "p4kx_param_"
NEUTRAL_SMOOTHNESS = 0.5
NEUTRAL_SMOOTHNESS_SHADERS = frozenset({"hardsurface", "layerblend_v2", "layer"})


@dataclass(frozen=True, slots=True)
class BuildContext:
    """What a graph needs besides the description: layer files, the mesh's palette, alphas.

    ``loadable`` says whether the file of a texture id loads; ``None`` means every texture does.
    A slot of any other texture counts as unwritten, so the graph uses the factors instead.
    """

    materials: Mapping[str, MaterialDesc]
    palette: Palette | None
    texture_alpha: Mapping[str, str]
    loadable: Callable[[str], bool] | None = None
    ddna_pairs: Mapping[str, str] = field(default_factory=dict)
    minimum_alpha: Callable[[str], float | None] | None = None
    unused_detail_red: Callable[[str], bool] | None = None

    def usable(self, desc: MaterialDesc) -> MaterialDesc:
        """Returns ``desc`` without the texture slots that cannot be loaded."""
        return desc if self.loadable is None else desc.with_textures_only(self.loadable)


class Surface(NamedTuple):
    """The colour, roughness, metallic and normal of a surface.

    ``normal`` and ``level`` (the Specular IOR Level) are ``None`` without a map.
    """

    colour: Ref | Colour
    roughness: Ref | float
    normal: Ref | None
    metallic: Ref | float = 0.0
    level: Ref | None = None


def luminance(colour: Colour) -> float:
    """Returns the Rec. 709 luminance of a linear colour."""
    return 0.2126 * colour[0] + 0.7152 * colour[1] + 0.0722 * colour[2]


def metal_share(specular: Colour) -> float:
    """Returns how metallic a specular colour is: a ramp over its luminance from 0.15 to 0.5."""
    return min(max((luminance(specular) - METAL_FROM) / (METAL_TO - METAL_FROM), 0.0), 1.0)


def unmasked_layer(parent: MaterialDesc, layer: MaterialDesc) -> bool:
    """Returns whether the layer uses the unmasked HardSurface paint projection."""
    return (
        parent.shader.casefold() == "hardsurface"
        and layer.shader.casefold() == "layer"
        and not parent.slot("blend")
        and not parent.slot("mask")
    )


def layer_factor(
    parent: MaterialDesc, layer: Layer, source: MaterialDesc, entry: PaletteColours | None
) -> Colour:
    """Resolves linear diffuse colour before the reflection map contributes to the surface."""
    tint = layer.tint_colour
    plain = unmasked_layer(parent, source)
    if entry:
        return multiply(entry.tint, source.diffuse if plain else tint or WHITE)
    if not plain or not tint or layer.palette or source.slot("diffuse"):
        return tint or source.diffuse
    mapped = source.slot("specular") is not None
    if mapped and "USE_SPECULAR_MAPS" not in parent.gen_mask:
        return tint
    if not mapped and tint != WHITE:
        return tint
    light = luminance(source.diffuse)
    if light < DARK_DIFFUSE and (
        (light > 0.0 and metal_share(source.specular) == 0.0)
        or (mapped and tint == WHITE and source.specular == WHITE)
    ):
        return multiply(tint, source.diffuse)
    return tint


def chromatic(colour: Colour) -> bool:
    """Uses the glTF baker's single-precision tolerance for neutral colours."""
    return max(colour) - min(colour) > 2**-23


def surface_metal_share(parent: MaterialDesc, layer: MaterialDesc, tint: Colour | None, specular: Colour) -> float:
    """Preserves coloured paint over a white layer with neutral metallic reflectance."""
    share = metal_share(specular)
    if (
        tint is not None
        and share == 1.0
        and chromatic(tint)
        and not chromatic(specular)
        and min(layer.diffuse) >= 1.0
        and unmasked_layer(parent, layer)
    ):
        return 0.0
    return share


def family_of(shader: str) -> str:
    """Returns ``surface``, ``glass``, ``decal``, ``hologram``, ``nodraw`` or ``unknown``."""
    name = shader.strip().lower()
    if name in SURFACE_SHADERS:
        return "surface"
    if name in GLASS_SHADERS:
        return "glass"
    if name in DECAL_SHADERS:
        return "decal"
    if name in HOLOGRAM_SHADERS:
        return "hologram"
    if name in NODRAW_SHADERS:
        return "nodraw"
    return "unknown"


def reads_vertex_colours(desc: MaterialDesc) -> bool:
    """Returns whether ``desc`` reads the vertex colours of its mesh.

    The package states it (``reads_vertex_colours``, the rule of ``Material::reads_vertex_colours``
    in p4kx-model, which also decides which primitives of the package meshes carry ``COLOR_0``). A package without
    the statement (before format 1.4) reads them for ``PER_VERTEX_TINT`` glass and for a layered
    surface without a blend or mask map, as the add-on did then.
    """
    if desc.stated_vertex_colours is not None:
        return desc.stated_vertex_colours
    family = family_of(desc.shader)
    if family == "glass":
        return PER_VERTEX_TINT in desc.gen_mask
    return family == "surface" and not (desc.slot("blend") or desc.slot("mask"))


def vertex_tint(builder: GraphBuilder, colour: Ref | Colour) -> tuple[Ref, Ref]:
    """Returns the material tinted by COLOR_0 and the attribute's separate alpha."""
    node = builder.add("ShaderNodeVertexColor", props={"layer_name": GLTF_COLOUR_ATTRIBUTE})
    vertex = Ref(node, "Color")
    tinted = vertex if colour == WHITE else builder.mix(vertex, colour, 1.0, blend="MULTIPLY")
    return tinted, Ref(node, "Alpha")


def plain_opaque(desc: MaterialDesc) -> bool:
    """Checks for a drawn, opaque surface without competing colour or emission inputs."""
    return (
        not (desc.gen_mask or desc.no_draw or desc.layers or desc.palette or desc.stencil or desc.emission)
        and desc.stated_vertex_colours is False and desc.alpha_mode == "opaque"
        and desc.opacity == 1.0 and desc.alpha_test == 0.0
    )


def signal_only_monitor(desc: MaterialDesc) -> bool:
    """Recognizes dense glass with a runtime signal as its only picture source."""
    if (
        desc.shader.casefold() != "monitor" or desc.name.casefold() != "rtt_screen"
        or desc.surface_type.casefold() != "glass_dense" or desc.two_sided or not plain_opaque(desc)
        or desc.textures or desc.diffuse != WHITE or desc.specular != BLACK
        or desc.emissive != BLACK or desc.glow != 0.0
    ):
        return False
    controls = {key.casefold(): desc.number(key) for key in desc.parameters}
    if "backcolour" in controls:
        return False
    for key in ("resolutionx", "resolutiony"):
        value = controls.get(key)
        if value is None or value <= 0 or not value.is_integer():
            return False
    return all((controls.get(key) or 0.0) > 0 for key in ("grainamount", "pixelvisibility", "viewangle"))


def has_static_picture(desc: MaterialDesc, texture_alpha: Mapping[str, str]) -> bool:
    """Recognizes a single static Monitor picture or the base artwork of a UI button."""
    shader = desc.shader.casefold()
    if shader not in ("monitor", "uimesh") or desc.layers or desc.palette or len(desc.textures) != 1:
        return False
    image = desc.slot("diffuse")
    if image is None or not image.texture or image.slot.casefold() != "texslot1":
        return False
    path = image.file.strip()
    if not path or path.startswith("$"):
        return False
    if shader == "monitor":
        return True
    # The pulse is a runtime effect. Only the image and its authored opacity are static.
    return (
        desc.gen_mask <= {"PULSEGRADIENT"}
        and desc.alpha_mode == "blend"
        and 0.0 < desc.opacity < 1.0
        and desc.alpha_test == 0.0
        and texture_alpha.get(image.texture) == "opacity"
        and not desc.stated_vertex_colours
        and desc.emissive == BLACK
        and desc.emission is None
        and metal_share(desc.specular) == 0.0
    )


class DisplayInputs(NamedTuple):
    """The background of a display and its optional static emission map."""

    background: Colour
    emission_map: TextureSlot | None = None
    warning: str | None = None
    reflectance: float | None = None


def _plastic_reflectance(desc: MaterialDesc, background: Colour) -> float | None:
    if (
        desc.surface_type.casefold() != "plastic_thin" or len(desc.textures) != 1
        or desc.two_sided or desc.alpha_mode != "opaque" or desc.opacity != 1.0 or desc.alpha_test != 0.0
        or reads_vertex_colours(desc) or desc.emissive != BLACK or desc.emission is not None
        or desc.number("EmissiveOpacity") != 0.0
    ):
        return None
    slot = desc.textures[0]
    path = slot.file.strip()
    if not path or path.startswith("$"):
        return None
    if (
        slot.slot.casefold() == "texslot9" and slot.usage == "other"
        and {"EMISSIVE_MAP"} <= desc.gen_mask <= {"EMISSIVE_MAP", "CRACKS"}
        and chromatic(desc.diffuse) and desc.specular == BLACK
    ):
        return 0.0
    red, green, blue = desc.diffuse
    strength = desc.specular[0]
    if (
        slot.slot.casefold() == "texslot2" and slot.usage == "normal"
        and desc.gen_mask == {"NORMAL_MAP", "EMISSIVE_REFLECTION"}
        and red == green == blue < min(background)
        and desc.specular == (strength,) * 3 and 0.0 < strength <= 0.04
    ):
        return strength
    return None


def _inactive_glass_display(desc: MaterialDesc) -> bool:
    return (
        desc.surface_type.casefold() == "glass_thin"
        and desc.opacity >= 1.0
        and desc.alpha_test == 0.0
        and desc.emissive == BLACK
        and "EMISSIVE_MAP" in desc.gen_mask
        and desc.number("EmissiveOpacity") == 0.0
    )


def display_inputs(desc: MaterialDesc) -> DisplayInputs | None:
    """Resolves static display inputs before unavailable images are filtered out."""
    if signal_only_monitor(desc):
        return DisplayInputs(
            BLACK,
            warning=f"Monitor {desc.name!r} approximates the unavailable runtime signal "
            "as a black, switched-off screen.",
        )
    if desc.shader.casefold() != "displayscreen" or desc.layers or desc.palette:
        return None
    background = desc.colour_parameter("BackColour")
    if background is None:
        return None
    reflectance = _plastic_reflectance(desc, background)
    if reflectance is not None:
        return DisplayInputs(desc.diffuse, reflectance=reflectance)
    target = None
    motif = None
    for slot in desc.textures:
        name = slot.file.strip().casefold()
        static = name not in ("", "$rendertotexture")
        if static and slot.usage == "diffuse":
            return None
        if slot.slot.casefold() == "texslot9":
            if target is not None:
                return None
            target = name
            if static:
                motif = slot
    if desc.diffuse != WHITE:
        red, green, blue = desc.diffuse
        if target != "$rendertotexture" or max(background) >= min(desc.diffuse):
            return None
        if not (red == green == blue or _inactive_glass_display(desc)):
            return None
    if motif is not None and (motif.file.lstrip().startswith("$") or "EMISSIVE_MAP" not in desc.gen_mask):
        return None
    return DisplayInputs(background, motif)


def multiply(a: Colour, b: Colour) -> Colour:
    """Returns the channel-wise product of two colours."""
    return (a[0] * b[0], a[1] * b[1], a[2] * b[2])
