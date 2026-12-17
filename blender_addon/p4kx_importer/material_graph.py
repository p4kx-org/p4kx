# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Maps a material description to a node graph (ADR-0100), without Blender.

The mapping is a pure function of the description, the layer descriptions it names, the mesh's
palette and the alpha meaning of the textures, so all of it is tested without Blender.
"""

from __future__ import annotations

from dataclasses import replace

from .graph_spec import GraphBuilder, GraphSpec, Ref
from .material_cloth import cloth_sheen
from .material_coverage import Coverage
from .material_emission import StaticEmission
from .material_finish import gloss_sample
from .material_glass import GlassSurface
from .material_layer_fallback import missing_primary_maps
from .material_layers import LayerBlending, macro_tiling
from .material_panel import bare_metal_tile, has_unit_macro, reflected_layer, reflection_panel
from .material_panel_shading import panel_shading
from .material_ping import is_animated_ping
from .material_projection import artwork_projection, strip_speed
from .material_tiles import illum_tile
from .package import BLENDER_NAME_BYTES
from .material_model import WHITE, Colour, Layer, MaterialDesc, PaletteColours, TextureSlot
from .material_surface import (
    DECAL_WEIGHT_FLOOR,
    MAX_PROPERTIES,
    METAL_FROM,
    METAL_TO,
    NEUTRAL_SMOOTHNESS,
    NEUTRAL_SMOOTHNESS_SHADERS,
    PARAM_PREFIX,
    SPECULAR_LEVEL_PER_F0,
    TINT_PALETTE_DECAL,
    BuildContext,
    Surface,
    display_inputs,
    family_of,
    has_static_picture,
    layer_factor,
    luminance,
    metal_share,
    surface_metal_share,
    vertex_tint,
)

__all__ = [
    "METAL_FROM",
    "METAL_TO",
    "SPECULAR_LEVEL_PER_F0",
    "BuildContext",
    "Surface",
    "build_graph",
    "family_of",
    "metal_share",
    "transparent_surface",
]


def build_graph(desc: MaterialDesc, context: BuildContext) -> GraphSpec:
    """Returns the node graph of ``desc`` as the game would draw it with ``context.palette``."""
    return _Maker(desc, context).build()


def transparent_surface(builder: GraphBuilder | None = None) -> GraphSpec:
    """Retains geometry with no static surface in the scene."""
    if builder is None:
        builder = GraphBuilder("nodraw")
        builder.spec.properties["p4kx_family"] = "nodraw"
    bsdf = builder.add("ShaderNodeBsdfTransparent", key="bsdf")
    out = builder.add("ShaderNodeOutputMaterial", key="output")
    builder.link(Ref(bsdf, "BSDF"), out, "Surface")
    builder.spec.alpha_mode = "blend"
    return builder.spec


class _Maker(LayerBlending, GlassSurface, Coverage):
    def __init__(self, desc: MaterialDesc, context: BuildContext) -> None:
        self.tile = illum_tile(desc, context)
        self.reflection_panel = reflection_panel(desc, context)
        self.unit_macro = has_unit_macro(desc, context)
        self.shading = panel_shading(desc, context)
        self.desc = context.usable(desc)
        self.context = context
        display = display_inputs(desc)
        self.projection = artwork_projection(desc, self.desc, context.texture_alpha)
        self.u_per_second = strip_speed(self.projection, desc)
        self.picture = self.projection is not None or (
            has_static_picture(desc, context.texture_alpha) and self.desc.slot("diffuse") is not None
        )
        self.sheen = cloth_sheen(desc, self.desc, context.texture_alpha)
        self.static_ping = is_animated_ping(desc)
        surface = display or self.picture or self.sheen or self.static_ping
        self.family = "surface" if surface else family_of(desc.shader)
        self.display_map = display.emission_map if display else None
        self.display_reflectance = display.reflectance if display else None
        if display:
            self.desc = replace(self.desc, diffuse=display.background)
        elif self.static_ping:
            self.desc = replace(self.desc, textures=())
        self.builder = GraphBuilder(self.family)
        if display and display.warning:
            self.builder.spec.warnings.append(display.warning)
        self._images: dict[tuple[str, float, tuple[float, float], tuple[float, float]], str] = {}

    def build(self) -> GraphSpec:
        desc, spec = self.desc, self.builder.spec
        spec.two_sided = desc.two_sided
        spec.properties = self._properties()
        if self._invisible():
            return transparent_surface(self.builder)
        if self.projection is not None and self.u_per_second is None:
            spec.warnings.append(
                f"{desc.shader} material {desc.name or desc.id!r} uses a static preview "
                f"without its {self.projection.value}."
            )
        elif self.static_ping:
            spec.warnings.append(
                f"Ping material {desc.name or desc.id!r} uses a static preview "
                "without animated noise, rim or intersection effects."
            )
        elif self.family == "unknown":
            spec.warnings.append(
                f"Shader {desc.shader!r} of material {desc.name or desc.id!r} is not known: "
                "a basic material is built."
            )
        surface = self._layered() if self.family == "surface" else self._base()
        self._principled(surface)
        return spec

    def _properties(self) -> dict[str, str]:
        properties = {
            "p4kx_material": self.desc.id,
            "p4kx_shader": self.desc.shader,
            "p4kx_family": self.family,
        }
        skipped = 0
        for name, value in list(self.desc.parameters.items())[:MAX_PROPERTIES]:
            key = PARAM_PREFIX + name
            if len(key.encode("utf-8")) > BLENDER_NAME_BYTES:
                skipped += 1
            else:
                properties[key] = value
        if skipped:
            self.builder.spec.warnings.append(
                f"Material {self.desc.name or self.desc.id!r} has {skipped} shader parameter(s) "
                "with a name too long to keep as a custom property."
            )
        return properties

    def _decal_colours(self) -> tuple[Colour, Colour, Colour] | None:
        """Returns the decal colours the masks of the stencil map take, if the material takes them.

        That is a stencil decal the package states with the palette entry ``decal`` whose palette
        states decal colours; any other decal keeps its stencil colour.
        """
        palette = self.context.palette
        if self.desc.palette != "decal" or palette is None or not self.desc.slot("stencil"):
            return None
        return palette.decal

    def _decal_paint(self, colours: tuple[Colour, Colour, Colour]) -> Ref:
        """Blend decal colours with red above blue where green is clear (ADR-0310)."""
        slot = self.desc.slot("stencil")
        assert slot is not None
        b = self.builder
        split = b.add("ShaderNodeSeparateColor")
        b.link(Ref(self._image(slot, 1.0), "Color"), split, "Color")
        mask_red, mask_green, mask_blue = (Ref(split, name) for name in ("Red", "Green", "Blue"))
        below_green = b.math("SUBTRACT", 1.0, mask_green)
        below_blue = b.math("SUBTRACT", 1.0, mask_blue)
        has_green = b.math("GREATER_THAN", mask_green, 0.0)
        clear_green = b.math("SUBTRACT", 1.0, has_green)
        red_over_blue = b.math("MULTIPLY", b.math("MULTIPLY", mask_red, mask_blue), clear_green)
        weight_red = b.math("MULTIPLY", b.math("MULTIPLY", mask_red, below_green), below_blue)
        weight_red = b.math("ADD", weight_red, red_over_blue)
        weight_green = b.math("MULTIPLY", mask_green, below_blue)
        weight_blue = b.math("SUBTRACT", mask_blue, red_over_blue)
        weights = (weight_red, weight_green, weight_blue)
        total = b.math("ADD", b.math("ADD", weight_red, weight_green), weight_blue)
        floor = b.math("MAXIMUM", total, DECAL_WEIGHT_FLOOR)
        weighted = [
            b.mix(colour, weight, 1.0, blend="MULTIPLY")
            for colour, weight in zip(colours, weights, strict=True)
        ]
        summed = b.mix(weighted[0], weighted[1], 1.0, blend="ADD")
        return b.mix(b.mix(summed, weighted[2], 1.0, blend="ADD"), floor, 1.0, blend="DIVIDE")

    def _entry(self) -> PaletteColours | None:
        palette = self.context.palette
        if palette is None:
            return None
        entry = palette.entry(self.desc.palette)
        if entry is None and self.family == "decal" and self._has_decal_placeholder():
            return palette.primary
        return entry

    def _has_decal_placeholder(self) -> bool:
        return any(s.file.startswith(TINT_PALETTE_DECAL) for s in self.desc.textures)

    def _base(self) -> Surface:
        entry = self._entry()
        stencil = self.desc.stencil
        factor = entry.tint if entry else (stencil and stencil.colour) or self.desc.diffuse
        if entry:
            smooth = entry.glossiness / 255.0
        elif self.desc.shader.lower() in NEUTRAL_SMOOTHNESS_SHADERS:
            smooth = NEUTRAL_SMOOTHNESS
        else:
            smooth = self.desc.shininess / 255.0
        specular = entry.specular if entry else self.desc.specular
        if self.tile:
            colour = self._tinted_image(self.tile.image, self.tile.textured.colour, 1.0)
            roughness, normal = self._finish(self.desc, smooth, 1.0, 1.0, False)
            return Surface(colour, roughness, normal, self.tile.textured.metallic)
        return self._surface(self.desc, factor, smooth, specular, 1.0, 1.0, entry is not None)

    def _tinted_image(self, slot: TextureSlot, factor: Colour, tiling: float) -> Ref:
        texture = Ref(self._image(slot, tiling), "Color")
        return texture if factor == WHITE else self.builder.mix(texture, factor, 1.0, blend="MULTIPLY")

    def _surface(
        self,
        desc: MaterialDesc,
        factor: Colour,
        smooth: float,
        specular: Colour,
        gloss_mult: float,
        tiling: float,
        painted: bool,
    ) -> Surface:
        b = self.builder
        diffuse: Ref | Colour = factor
        if slot := desc.slot("diffuse"):
            diffuse = self._tinted_image(slot, factor, tiling)
        elif decal := self._decal_colours():
            diffuse = self._decal_paint(decal)
        if slot := desc.slot("occlusion"):
            diffuse = b.mix(diffuse, Ref(self._image(slot, tiling), "Color"), 1.0, blend="MULTIPLY")
        if self.shading.detail_strength and (slot := desc.slot("detail")) and not (
            desc.shader.casefold() == "cloth" and desc.number("DetailDiffuseScale") == 0.0
        ):
            split = b.add("ShaderNodeSeparateColor")
            b.link(Ref(self._image(slot, tiling), "Color"), split, "Color")
            diffuse = b.mix(diffuse, Ref(split, "Red"), self.shading.detail_strength, blend="OVERLAY")
        # Unit palette factors leave the sampled albedo and reflectance unchanged.
        tint = factor if painted and (factor != WHITE or specular != WHITE) else None
        colour, metallic, level = self._metal(desc, diffuse, specular, tiling, tint)
        roughness, normal = self._finish(desc, smooth, gloss_mult, tiling, painted)
        return Surface(colour, roughness, normal, metallic, level)

    def _finish(
        self, desc: MaterialDesc, smooth: float, gloss_mult: float, tiling: float, painted: bool,
    ) -> tuple[Ref | float, Ref | None]:
        """Resolves normal and roughness independently of the surface colour."""
        b = self.builder
        normal: Ref | None = None
        smoothness: Ref | float | None = None
        if slot := desc.slot("normal"):
            image = self._image(slot, tiling)
            normal = self._normal_map(slot, image)
            smoothness = self._normal_smoothness(slot, tiling, image)
        if smoothness is None and (slot := desc.slot("gloss")):
            smoothness = gloss_sample(b, self._image(slot, tiling), self.desc, self.context.palette)
        if smoothness is None:
            roughness = min(max(1.0 - smooth * gloss_mult, 0.0), 1.0)
            return roughness, normal
        if painted and self.desc.shader.casefold() == "hardsurface":
            smoothness = b.math("MULTIPLY", smoothness, smooth)
        scaled = smoothness if gloss_mult == 1.0 else b.math("MULTIPLY", smoothness, gloss_mult)
        return b.math("SUBTRACT", 1.0, scaled, clamp=True), normal

    def _normal_map(self, slot: TextureSlot, image: str) -> Ref:
        """Converts a normal texture to a shading vector, flipping Y for paired DDS images."""
        b = self.builder
        mapped = b.add("ShaderNodeNormalMap", props={"space": "TANGENT"})
        colour = Ref(image, "Color")
        if slot.texture in self.context.ddna_pairs:
            separated = b.add("ShaderNodeSeparateColor")
            b.link(colour, separated, "Color")
            flipped = b.math("SUBTRACT", 1.0, Ref(separated, "Green"))
            combined = b.add("ShaderNodeCombineColor")
            b.link(Ref(separated, "Red"), combined, "Red")
            b.link(flipped, combined, "Green")
            b.link(Ref(separated, "Blue"), combined, "Blue")
            colour = Ref(combined, "Color")
        b.link(colour, mapped, "Color")
        return Ref(mapped, "Normal")

    def _normal_smoothness(self, slot: TextureSlot, tiling: float, image: str) -> Ref | None:
        """Reads smoothness from DDNA alpha or its separate DDS companion."""
        key = slot.texture or ""
        companion = self.context.ddna_pairs.get(key)
        if companion is None:
            return Ref(image, "Alpha") if self.context.texture_alpha.get(key) == "smoothness" else None
        if self.context.loadable is not None and not self.context.loadable(companion):
            return None
        smooth_image = self._image(replace(slot, texture=companion), tiling)
        smooth_channels = self.builder.add("ShaderNodeSeparateColor")
        self.builder.link(Ref(smooth_image, "Color"), smooth_channels, "Color")
        return Ref(smooth_channels, "Red")

    def _metal(
        self,
        desc: MaterialDesc,
        diffuse: Ref | Colour,
        specular: Colour,
        tiling: float,
        tint: Colour | None,
    ) -> tuple[Ref | Colour, Ref | float, Ref | None]:
        b = self.builder
        if self.picture or self.static_ping or missing_primary_maps(self.desc, desc, self.context):
            return diffuse, 0.0, None
        share = surface_metal_share(self.desc, desc, tint, specular)
        if self.unit_macro:
            return diffuse, share, None
        if slot := desc.slot("specular"):
            texture = Ref(self._image(slot, tiling), "Color")
            if tint is not None:
                grey = b.add("ShaderNodeRGBToBW")
                b.link(texture, grey, "Color")
                scale = SPECULAR_LEVEL_PER_F0 * luminance(specular)
                colour = self._by_share(diffuse, specular, share)
                return colour, share, b.math("MULTIPLY", Ref(grey, "Val"), scale, clamp=True)
            # Reflectance is the specular map times the material's Specular colour.
            reflected = texture if specular == WHITE else b.mix(texture, specular, 1.0, blend="MULTIPLY")
            grey = b.add("ShaderNodeRGBToBW")
            b.link(reflected, grey, "Color")
            texel = Ref(grey, "Val")
            ramp = b.add("ShaderNodeMapRange", props={"data_type": "FLOAT", "clamp": True})
            b.put(ramp, "Value", texel)
            b.put(ramp, "From Min", METAL_FROM)
            b.put(ramp, "From Max", METAL_TO)
            metallic = Ref(ramp, "Result")
            level = b.math("MULTIPLY", texel, SPECULAR_LEVEL_PER_F0, clamp=True)
            return b.mix(diffuse, reflected, metallic), metallic, level
        return self._by_share(diffuse, specular, share), share, None

    def _by_share(self, diffuse: Ref | Colour, specular: Colour, share: float) -> Ref | Colour:
        if share == 0.0:
            return diffuse
        if share == 1.0:
            return specular
        return self.builder.mix(diffuse, specular, share)

    def _layer_surface(self, layer: Layer, desc: MaterialDesc) -> Surface:
        palette = self.context.palette
        entry = palette.entry(layer.palette) if palette else None
        smooth = entry.glossiness / 255.0 if entry else NEUTRAL_SMOOTHNESS
        gloss = 1.0 if layer.gloss_mult is None else layer.gloss_mult
        repeat = layer.uv_tiling or 1.0
        if self.reflection_panel and entry and reflected_layer(desc, entry):
            colour = entry.specular
        elif tile := bare_metal_tile(self.desc, layer, desc, self.context):
            colour = self._tinted_image(tile, desc.specular, repeat)
        else:
            colour = None
        if colour is not None:
            roughness, normal = self._finish(desc, smooth, gloss, repeat, entry is not None)
            return Surface(colour, roughness, normal, 1.0)
        factor = layer_factor(self.desc, layer, desc, entry)
        specular = entry.specular if entry else desc.specular
        return self._surface(desc, factor, smooth, specular, gloss, repeat, entry is not None)

    def _image(self, slot: TextureSlot, tiling: float) -> str:
        key = (slot.texture or "", tiling, slot.tiling, slot.offset)
        cached = self._images.get(key)
        if cached is not None:
            return cached
        b = self.builder
        image = b.add("ShaderNodeTexImage", texture=slot.texture)
        scale = (slot.tiling[0] * tiling, slot.tiling[1] * tiling)
        if self.u_per_second is not None or scale != (1.0, 1.0) or slot.offset != (0.0, 0.0):
            coordinates = b.add("ShaderNodeTexCoord")
            mapping = b.add(
                "ShaderNodeMapping",
                props={"vector_type": "POINT"},
                inputs={"Location": (*slot.offset, 0.0), "Scale": (*scale, 1.0)},
            )
            b.spec.node(mapping).u_per_second = self.u_per_second
            b.link(Ref(coordinates, "UV"), mapping, "Vector")
            b.link(Ref(mapping, "Vector"), image, "Vector")
        self._images[key] = image
        return image

    def _principled(self, surface: Surface) -> None:
        desc, b = self.desc, self.builder
        bsdf = b.add("ShaderNodeBsdfPrincipled", key="bsdf")
        out = b.add("ShaderNodeOutputMaterial", key="output")
        colour = surface.colour
        film_alpha = None
        if self.family == "glass":
            colour, film_alpha = self._glass_inputs(colour)
        elif (
            desc.shader.casefold() == "illum"
            and desc.stated_vertex_colours
            and "VERTCOLORS" in desc.gen_mask
            and not (desc.palette or desc.layers)
        ):
            colour, _ = vertex_tint(b, colour)
        b.put(bsdf, "Base Color", colour)
        b.put(bsdf, "Roughness", surface.roughness)
        if surface.normal is not None:
            b.link(surface.normal, bsdf, "Normal")
        b.put(bsdf, "Metallic", surface.metallic)
        if self.projection is not None:
            b.put(bsdf, "Specular IOR Level", 0.0)
        elif self.display_reflectance is not None:
            b.put(bsdf, "Specular IOR Level", self.display_reflectance * SPECULAR_LEVEL_PER_F0)
        elif surface.level is not None:
            b.link(surface.level, bsdf, "Specular IOR Level")
        if self.sheen is not None:
            b.put(bsdf, "Sheen Weight", self.sheen.weight)
            b.put(bsdf, "Sheen Tint", self.sheen.tint)
            b.put(bsdf, "Sheen Roughness", self.sheen.roughness)
        self._emission(bsdf)
        if self.family == "hologram":
            b.put(bsdf, "Emission Color", colour)
            b.spec.node(bsdf).inputs["Emission Strength"] = max(desc.glow, 1.0)
        alpha = self._alpha()
        if self.family == "glass":
            b.link(self._glass_surface(bsdf, colour, alpha, film_alpha), out, "Surface")
            return
        b.link(Ref(bsdf, "BSDF"), out, "Surface")
        if alpha is not None:
            b.put(bsdf, "Alpha", alpha)

    def _emission(self, bsdf: str) -> None:
        b, desc = self.builder, self.desc
        active = desc.glow > 0 and any(channel > 0 for channel in desc.emissive)
        macro = desc.shader.casefold() == "hardsurface" and "MACRO_EMISSIVE_MAP" in desc.gen_mask
        preview = desc.emission
        if slot := self.display_map:
            if not active:
                return
            preview = StaticEmission(slot.slot, slot.file, desc.emissive, desc.glow)
        if preview is not None:
            slots = [
                slot for slot in desc.textures
                if slot.slot == preview.slot and slot.file == preview.file and slot.texture
            ]
            if len(slots) == 1:
                tiling = macro_tiling(desc, "EmissiveTiling") if macro else 1.0
                sampled = Ref(self._image(slots[0], tiling), "Color")
                if preview.tint == WHITE:
                    value = sampled
                else:
                    tint = b.add(
                        "ShaderNodeMix",
                        props={"data_type": "RGBA", "blend_type": "MULTIPLY"},
                        inputs={"Factor": 1.0, "B": preview.tint},
                    )
                    b.link(sampled, tint, "A")
                    value = Ref(tint, "Result")
                b.put(bsdf, "Emission Color", value)
                b.spec.node(bsdf).inputs["Emission Strength"] = preview.strength
                return
        if active and self.display_map is None and not macro:
            b.spec.node(bsdf).inputs["Emission Color"] = desc.emissive
            b.spec.node(bsdf).inputs["Emission Strength"] = desc.glow
