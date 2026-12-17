# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""The layered surface of a material: its layers blended by the blend mask, wear or vertex colours."""

from __future__ import annotations

from dataclasses import replace

from .graph_groups import LAYER_BLEND, MACRO_NORMAL, WEAR
from .graph_spec import Ref
from .material_layer_fallback import Resolved, intact_base
from .material_model import Colour, Layer, MaterialDesc
from .material_surface import (
    MASKED_LAYERS,
    MAX_BLENDED_LAYERS,
    BuildContext,
    Surface,
    reads_vertex_colours,
)

# A weight sum at or below this is no weight at all (``f32::EPSILON`` of the Rust writer).
WEIGHT_EPSILON = 1.1920929e-07
MAX_MACRO_TILING = 4096.0


def macro_tiling(desc: MaterialDesc, parameter: str = "MacroTiling") -> float:
    """Returns the parent map's positive UV scale within the glTF bake limit."""
    for name in desc.parameters:
        if name.casefold() == parameter.casefold():
            value = desc.number(name)
            return min(value, MAX_MACRO_TILING) if value is not None and value > 0.0 else 1.0
    return 1.0


def _layer_inputs(desc: MaterialDesc) -> MaterialDesc:
    """Excludes HardSurface stencil and breakup masks from layer blending."""
    if desc.shader.casefold() != "hardsurface" or "STENCIL_MAP" not in desc.gen_mask:
        return desc
    stencil = {"texslot7"}
    if desc.number("StencilBreakupTiling") is not None:
        stencil.add("texslot8")
    textures = tuple(
        slot for slot in desc.textures if slot.usage != "mask" or slot.slot.casefold() not in stencil
    )
    if len(textures) == len(desc.textures):
        return desc
    # Infer legacy vertex use before excluding the stencil from layer sampling.
    return replace(desc, textures=textures, stated_vertex_colours=reads_vertex_colours(desc))


def _inactive_detail(parent: MaterialDesc, layer: Layer, source: MaterialDesc) -> bool:
    strength = source.number("DetailDiffuse")
    if "USE_DETAIL_MAPS" not in parent.gen_mask:
        return bool(layer.palette) and strength is not None
    if strength != 0 or parent.gen_mask != {
        "MACRO_AO_MAP", "MACRO_NORMAL_MAP", "VERTCOLORS", "WEAR_LAYER", "USE_DAMAGE_MAP", "USE_DETAIL_MAPS",
    }:
        return False
    return (
        reads_vertex_colours(parent) and len(parent.textures) == 2
        and tuple(binding.name.casefold() for binding in parent.layers) == ("primary", "wear")
        and {(t.slot.casefold(), t.usage) for t in parent.textures} == {("texslot1", "diffuse"), ("texslot3", "normal")}
    )


def layer_maps(parent: MaterialDesc, layer: Layer, source: MaterialDesc) -> MaterialDesc:
    """Resolves the colour inputs enabled by this layer binding."""
    if (
        parent.shader.casefold() == "hardsurface" and source.shader.casefold() == "layer"
        and {"VERTCOLORS", "WEAR_LAYER"} <= parent.gen_mask
        and _inactive_detail(parent, layer, source)
    ):
        detail = source.slot("detail")
        if detail and detail.slot.casefold() == "texslot7":
            source = replace(source, textures=tuple(slot for slot in source.textures if slot is not detail))
    return _layer_reflectance(parent, layer, source)


def _layer_reflectance(parent: MaterialDesc, layer: Layer, source: MaterialDesc) -> MaterialDesc:
    """Resolves an unclassified colour reflection map only for this unpainted layer binding."""
    if (
        parent.shader.casefold() != "hardsurface"
        or "USE_SPECULAR_MAPS" not in parent.gen_mask
        or layer.palette
        or source.shader.casefold() != "layer"
        or source.slot("specular")
    ):
        return source
    slots = [slot for slot in source.textures if slot.slot == "TexSlot6"]
    if len(slots) != 1:
        return source
    tile = slots[0]
    path = tile.file.strip()
    if (
        tile.usage != "other"
        or not tile.texture
        or path.startswith("$")
        or not path.rsplit(".", 1)[0].casefold().endswith(("_spec_colored", "_specular"))
    ):
        return source
    textures = tuple(
        replace(slot, usage="specular") if slot is tile else slot for slot in source.textures
    )
    return replace(source, textures=textures)


class LayerBlending:
    """Builds the blend of the layers of ``desc``; mixed into the material maker (ADR-0100, ADR-0207)."""

    def _layered(self) -> Surface:
        desc = self.desc
        context: BuildContext = self.context
        resolved: list[Resolved] = [
            (at, layer, context.materials[layer.material])
            for at, layer in enumerate(desc.layers)
            if layer.material in context.materials
        ]
        resolved = [
            (at, layer, context.usable(layer_maps(desc, layer, layer_desc)))
            for at, layer, layer_desc in resolved
        ]
        if not resolved:
            return self._base()
        self.desc = desc = _layer_inputs(desc)
        diffuse = desc.slot("diffuse")
        hard_surface = desc.shader.casefold() == "hardsurface"
        macro = hard_surface and "MACRO_AO_MAP" in desc.gen_mask
        own_colour = diffuse is not None and not macro
        use_channels = not desc.slot("blend") and (desc.slot("mask") or reads_vertex_colours(desc))
        if intact := intact_base(desc, resolved, context):
            surface = self._layer_surface(*intact)
        elif desc.slot("blend"):
            surface = self._by_precedence(resolved)
        elif use_channels:
            surface = self._by_channels(resolved, own_colour)
        else:
            surface = self._by_position(resolved)
        if surface is None:
            return self._base()
        if hard_surface and "MACRO_NORMAL_MAP" in desc.gen_mask and not (use_channels and own_colour):
            surface = self._with_macro_normal(surface)
        # The macro map shades the resolved paint without occupying a blend channel.
        if macro and (shade := diffuse or self.shading.occlusion):
            image = Ref(self._image(shade, macro_tiling(desc)), "Color")
            return surface._replace(colour=self.builder.mix(surface.colour, image, 1.0, blend="MULTIPLY"))
        if diffuse and not use_channels:
            return surface._replace(colour=self._base().colour)
        return surface

    def _with_macro_normal(self, surface: Surface) -> Surface:
        """Combines the parent's normal with the blended layers without replacing their finish."""
        slot = self.desc.slot("normal")
        if not slot or slot.slot.casefold() != "texslot3":
            return surface
        macro = self._normal_map(slot, self._image(slot, macro_tiling(self.desc)))
        if surface.normal is None:
            return surface._replace(normal=macro)
        node = self.builder.add("ShaderNodeGroup", group=MACRO_NORMAL)
        self.builder.link(surface.normal, node, "Layer Normal")
        self.builder.link(macro, node, "Macro Normal")
        return surface._replace(normal=Ref(node, "Normal"))

    def _by_channels(self, resolved: list[Resolved], own_colour: bool) -> Surface:
        desc = self.desc
        pairs = [(layer, layer_desc) for _, layer, layer_desc in resolved]
        if own_colour:
            foundation = self._base()
        else:
            foundation = self._layer_surface(*pairs[0])
            pairs = pairs[1:]
        if len(pairs) > MAX_BLENDED_LAYERS:
            self.builder.spec.warnings.append(
                f"Material {desc.name or desc.id!r} has {len(pairs) + 1} layers: "
                f"only the first {MAX_BLENDED_LAYERS + 1} are blended."
            )
            pairs = pairs[:MAX_BLENDED_LAYERS]
        if not pairs:
            return foundation
        channels = self._blend_channels()
        wear = self._wear_for([layer for layer, _ in pairs])
        current = foundation
        for channel, (layer, layer_desc) in zip(channels, pairs):
            current = self._blend(current, self._worn_surface(layer, layer_desc, wear), channel)
        return current

    def _by_precedence(self, resolved: list[Resolved]) -> Surface | None:
        """Blends the base layers of a blend mask by precedence, then the layers after them.

        A base layer is one of the first ``MASKED_LAYERS`` positions of ``MatLayers``. Red takes the
        first, green the second and blue the third, each above the ones after it; a missing layer is
        skipped and the last base layer present takes what no channel claims. The layers after the
        base layers take their share by position, as the glTF bake does.
        """
        desc = self.desc
        base = [item for item in resolved if item[0] < MASKED_LAYERS]
        if not base:
            return self._by_position(resolved)
        wear = self._wear_for([layer for _, layer, _ in resolved])
        surfaces = [self._worn_surface(layer, layer_desc, wear) for _, layer, layer_desc in base]
        current = surfaces[-1]
        if len(surfaces) > 1:
            channels = self._blend_channels()
            for index in range(len(surfaces) - 2, -1, -1):
                current = self._blend(current, surfaces[index], channels[base[index][0]])
        current = current._replace(level=surfaces[0].level)
        shares = self._rest_shares([at for at, _, _ in resolved])
        rest = [item for item in resolved if item[0] >= MASKED_LAYERS]
        mass = 1.0 - sum(shares)
        for (_, layer, layer_desc), share in zip(rest, shares):
            mass += share
            if share > 0.0:
                above = self._worn_surface(layer, layer_desc, wear)
                current = self._blend(current, above, min(share / mass, 1.0))
        return current

    def _by_position(self, resolved: list[Resolved]) -> Surface | None:
        """Blends the layers by their position weights, for a material without a blend source.

        The first layer weighs ``1 - WearBlendBase`` and the others ``WearBlendBase`` between them
        (ADR-0097), as the package states them. With no weight at all the first layer takes
        everything; the material keeps its own colours only when that layer is missing.
        """
        weights = self._position_weights([at for at, _, _ in resolved])
        if weights is None:
            return None
        wear = self._wear_for([layer for _, layer, _ in resolved])
        surfaces = [self._worn_surface(layer, layer_desc, wear) for _, layer, layer_desc in resolved]
        current, mass = surfaces[0], weights[0]
        for surface, weight in zip(surfaces[1:], weights[1:]):
            if weight > 0.0:
                mass += weight
                current = self._blend(current, surface, min(weight / mass, 1.0))
        return current

    def _position_weights(self, present: list[int]) -> list[float] | None:
        """Returns the weight of each layer in ``present``, or ``None`` for the own colours.

        A package of format 1.5 states the shares (``Material::layer_shares``). For an older one
        the same rule is applied here: no weight at all gives the first layer everything when it
        is present, else the own colours.
        """
        desc = self.desc
        if desc.layer_shares is not None:
            weights = [desc.layer_shares[at] for at in present]
            return weights if sum(weights) > WEIGHT_EPSILON else None
        wear = min(max(desc.number("WearBlendBase") or 0.0, 0.0), 1.0)
        others = max(len(desc.layers) - 1, 1)
        weights = [1.0 - wear if at == 0 else wear / others for at in present]
        total = sum(weights)
        if total > WEIGHT_EPSILON:
            return [weight / total for weight in weights]
        if present and present[0] == 0:
            return [1.0, *(0.0 for _ in present[1:])]
        return None

    def _rest_shares(self, present: list[int]) -> list[float]:
        """Returns the share by position of each layer after the base layers, as the bake has it."""
        weights = self._position_weights(present)
        if weights is None:
            return [0.0 for at in present if at >= MASKED_LAYERS]
        return [weight for at, weight in zip(present, weights) if at >= MASKED_LAYERS]

    def _wear_for(self, layers: list[Layer]) -> Ref | float | None:
        if any(layer.wear_tint for layer in layers):
            return self._wear_factor()
        return None

    def _worn_surface(
        self, layer: Layer, layer_desc: MaterialDesc, wear: Ref | float | None
    ) -> Surface:
        surface = self._layer_surface(layer, layer_desc)
        if layer.wear_tint and wear is not None:
            surface = surface._replace(colour=self._worn(surface.colour, layer.wear_tint, wear))
        return surface

    def _blend_channels(self) -> list[Ref]:
        b = self.builder
        if slot := self.desc.slot("blend") or self.desc.slot("mask"):
            source = self._image(slot, 1.0)
            split = b.add("ShaderNodeSeparateColor")
            b.link(Ref(source, "Color"), split, "Color")
            return [Ref(split, "Red"), Ref(split, "Green"), Ref(split, "Blue"), Ref(source, "Alpha")]
        source = b.add("ShaderNodeVertexColor")
        split = b.add("ShaderNodeSeparateColor")
        b.link(Ref(source, "Color"), split, "Color")
        worn = b.math("SUBTRACT", 1.0, Ref(split, "Red"), clamp=True)
        if (base := self.desc.number("WearBlendBase")) is not None:
            worn = b.math("MULTIPLY", worn, base, clamp=True)
        return [worn, Ref(split, "Green"), Ref(split, "Blue"), Ref(source, "Alpha")]

    def _wear_factor(self) -> Ref | float | None:
        b = self.builder
        base = self.desc.number("WearBlendBase")
        if slot := self.desc.slot("wear"):
            bw = b.add("ShaderNodeRGBToBW")
            b.link(Ref(self._image(slot, 1.0), "Color"), bw, "Color")
            value = Ref(bw, "Val")
            return value if base is None else b.math("MULTIPLY", value, base)
        return base

    def _worn(self, colour: Ref | Colour, tint: Colour, factor: Ref | float) -> Ref:
        b = self.builder
        node = b.add("ShaderNodeGroup", group=WEAR)
        b.put(node, "Colour", colour)
        b.put(node, "Wear Tint", tint)
        b.put(node, "Wear", factor)
        return Ref(node, "Colour")

    def _blend(self, below: Surface, above: Surface, factor: Ref | float) -> Surface:
        b = self.builder
        node = b.add("ShaderNodeGroup", group=LAYER_BLEND)
        b.put(node, "Colour A", below.colour)
        b.put(node, "Colour B", above.colour)
        b.put(node, "Roughness A", below.roughness)
        b.put(node, "Roughness B", above.roughness)
        b.put(node, "Metallic A", below.metallic)
        b.put(node, "Metallic B", above.metallic)
        b.put(node, "Factor", factor)
        colour, roughness, metallic = Ref(node, "Colour"), Ref(node, "Roughness"), Ref(node, "Metallic")
        normal_a, normal_b = below.normal, above.normal
        if normal_a is None and normal_b is None:
            return Surface(colour, roughness, None, metallic, below.level)
        geometry = b.add("ShaderNodeNewGeometry")
        b.put(node, "Normal A", normal_a or Ref(geometry, "Normal"))
        b.put(node, "Normal B", normal_b or Ref(geometry, "Normal"))
        return Surface(colour, roughness, Ref(node, "Normal"), metallic, below.level)
