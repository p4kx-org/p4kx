# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Coverage of static material surfaces in a Blender package."""

from __future__ import annotations

from .graph_spec import GraphBuilder, Ref
from .material_model import BLACK, WHITE, MaterialDesc, TextureSlot
from .material_surface import BuildContext, metal_share


def _unmasked_parent(desc: MaterialDesc, context: BuildContext) -> bool:
    if "MACRO_AO_MAP" not in desc.gen_mask:
        return not desc.textures
    if len(desc.textures) != 1:
        return False
    macro = desc.textures[0]
    return (
        macro.slot.casefold() == "texslot1" and macro.usage == "diffuse"
        and macro.texture is not None and context.texture_alpha.get(macro.texture) == "none"
        and (context.loadable is None or context.loadable(macro.texture))
    )


def _primary_only(desc: MaterialDesc, context: BuildContext) -> bool:
    if len(desc.layers) == 1:
        return desc.layer_shares in (None, (1.0,)) and not any(
            slot.usage in {"diffuse", "mask", "stencil", "blend"} for slot in desc.textures
        )
    # Vertex wear scales the inverted red channel by WearBlendBase independently of the layer shares.
    if (
        len(desc.layers) != 2 or desc.layer_shares != (1.0, 0.0)
        or desc.opacity != 1.0 or desc.number("WearBlendBase") != 0.0
        or not {"PARALLAX_OCCLUSION_MAPPING", "WEAR_LAYER"} <= desc.gen_mask
        or not _unmasked_parent(desc, context)
    ):
        return False
    wear = desc.layers[1]
    source = context.materials.get(wear.material) if wear.material else None
    return wear.name.casefold() == "wear" and source is not None and source.shader.casefold() == "layer"


def primary_cutout(desc: MaterialDesc, context: BuildContext) -> TextureSlot | None:
    """Returns the primary diffuse tile when it alone defines the surface cutout."""
    tile = masked_primary_tile(desc, context)
    return tile if tile and context.texture_alpha.get(tile.texture) == "opacity" else None


def masked_primary_tile(desc: MaterialDesc, context: BuildContext) -> TextureSlot | None:
    """Returns the sole visible primary colour image of a masked surface."""
    desc = context.materials.get(desc.id, desc)
    if (
        desc.shader.casefold() != "hardsurface"
        or desc.alpha_mode != "mask" or not 0.0 < desc.alpha_test <= 1.0
        or desc.stencil or "STENCIL_MAP" in desc.gen_mask
        or not _primary_only(desc, context)
    ):
        return None
    layer = desc.layers[0]
    if layer.name.casefold() != "primary" or not layer.material:
        return None
    source = context.materials.get(layer.material)
    if source is None or source.shader.casefold() != "layer":
        return None
    tiles = [
        slot for slot in source.textures
        if slot.usage == "diffuse" or slot.slot.casefold() == "texslot1"
    ]
    if len(tiles) != 1:
        return None
    slot = tiles[0]
    if (
        slot.usage != "diffuse"
        or slot.slot.casefold() != "texslot1"
        or not slot.texture
        or (context.loadable is not None and not context.loadable(slot.texture))
    ):
        return None
    return slot


def _missing_decal_motif(desc: MaterialDesc, context: BuildContext) -> bool:
    """Identifies a missing colour image whose remaining normal cannot supply coverage."""
    if (
        desc.alpha_mode == "mask" or desc.alpha_test != 0.0
        or desc.stencil or desc.layers or desc.palette or desc.emission
        or (desc.glow > 0.0 and desc.emissive != BLACK)
        or desc.diffuse != WHITE or metal_share(desc.specular) > 0.0
        or any(slot.texture and slot.usage != "normal" for slot in desc.textures)
    ):
        return False
    authored = context.materials.get(desc.id, desc).textures
    return (
        any(slot.usage == "diffuse" and slot.file.strip() for slot in authored)
        and not any(slot.file.lstrip().startswith("$") for slot in authored)
    )


def _decal_opacity(desc: MaterialDesc) -> float | None:
    """Returns the opacity scale of a plain Illum decal with fractional coverage."""
    required = {"DECAL", "DECAL_OPACITY_MAP"}
    if (
        desc.shader.casefold() != "illum" or not 0.0 < desc.alpha_test <= 1.0
        or not required <= desc.gen_mask <= required | {"VERTCOLORS", "USE_DAMAGE_MAP"}
        or desc.layers or len(desc.textures) != 1
    ):
        return None
    scale = desc.first_component("DecalDiffuseOpacity")
    if scale is None or not 0.0 < scale <= 1.0:
        return None
    return scale * min(max(desc.opacity, 0.0), 1.0)


def _cutout(builder: GraphBuilder, alpha: Ref, threshold: float) -> Ref:
    """Keeps texels at the cutoff, including fully opaque texels at a threshold of one."""
    return builder.math("SUBTRACT", 1.0, builder.math("LESS_THAN", alpha, threshold))


class Coverage:
    """Maps masks and runtime-only surfaces to static coverage."""

    context: BuildContext
    builder: GraphBuilder
    desc: MaterialDesc
    family: str

    def _invisible(self) -> bool:
        desc = self.desc
        if desc.no_draw or self.family == "nodraw":
            return True
        shader = desc.shader.casefold()
        if shader == "uiplane" and any(
            t.slot.casefold() == "texslot9" and t.file.casefold() == "$rendertotexture"
            for t in desc.textures
        ):
            return True
        if shader == "vfx_transparent" and desc.opacity < min(1.0, desc.alpha_test):
            return True
        if (
            shader == "illum"
            and desc.alpha_test > 0.0
            and "DECAL" in desc.gen_mask
            and (
                desc.gen_mask.intersection({"DECAL_OPACITY_MAP", "DISPLACEMENT_MAPPING"})
                or self._parallax_overlay()
            )
            and not (desc.slot("mask") or desc.slot("stencil"))
        ):
            image = desc.slot("diffuse")
            if not image or not image.texture or self.context.texture_alpha.get(image.texture) != "opacity":
                return True
            if self.context.minimum_alpha is not None:
                minimum = self.context.minimum_alpha(image.texture)
                if minimum is None or minimum >= min(1.0, desc.alpha_test):
                    return True
        return self._colourless_decal()

    def _parallax_overlay(self) -> bool:
        """Recognizes blended relief from the declared maps even if an image failed to load."""
        desc = self.context.materials.get(self.desc.id, self.desc)
        return (
            "PARALLAX_OCCLUSION_MAPPING" in desc.gen_mask
            and "SPECULAR_MAP" not in desc.gen_mask
            and desc.palette is None
            and desc.diffuse == BLACK
            and desc.specular == WHITE
            and {"diffuse", "displacement"} <= {slot.usage for slot in desc.textures}
        )

    def _colourless_decal(self) -> bool:
        """Returns whether a decal lacks a static motif or only contributes surface relief."""
        desc = self.desc
        if self.family == "decal":
            if not desc.textures or _missing_decal_motif(desc, self.context):
                return True
            if desc.alpha_test > 0.0 and not (
                desc.slot("diffuse") or desc.slot("mask") or desc.slot("stencil")
            ):
                return True
        if desc.stencil and not (
            desc.stencil.drawn and (desc.slot("stencil") or desc.slot("diffuse"))
        ):
            return True
        opacity = desc.number("DecalDiffuseOpacity")
        return "DECAL" in desc.gen_mask and opacity is not None and opacity <= 0.0

    def _alpha(self) -> Ref | float | None:
        desc, b = self.desc, self.builder
        mode = "blend" if self.family in ("glass", "decal", "hologram") else desc.alpha_mode
        self.builder.spec.alpha_mode = mode
        if mode not in ("mask", "blend"):
            return None
        source: Ref | None = None
        cap = desc.shader.lower() == "hairpbr" and "HAIR_CAP" in desc.gen_mask
        if slot := desc.slot("stencil"):
            # The red channel of a stencil map is the opacity of the motif; with decal colours,
            # the strongest of its three masks.
            split = b.add("ShaderNodeSeparateColor")
            b.link(Ref(self._image(slot, 1.0), "Color"), split, "Color")
            source = Ref(split, "Red")
            if self._decal_colours():
                strongest = b.math("MAXIMUM", source, Ref(split, "Green"))
                source = b.math("MAXIMUM", strongest, Ref(split, "Blue"))
        elif (slot := desc.slot("mask")) and (slot.texture or not cap):
            bw = b.add("ShaderNodeRGBToBW")
            b.link(Ref(self._image(slot, 1.0), "Color"), bw, "Color")
            source = Ref(bw, "Val")
        elif (
            (slot := desc.slot("diffuse"))
            and slot.texture
            and self.context.texture_alpha.get(slot.texture) == "opacity"
        ):
            source = Ref(self._image(slot, 1.0), "Alpha")
            if mode == "mask":
                scale = _decal_opacity(self.context.materials.get(desc.id, desc))
                if scale is not None:
                    b.spec.alpha_mode = "blend"
                    coverage = b.math("MULTIPLY", source, _cutout(b, source, desc.alpha_test))
                    return b.math("MULTIPLY", coverage, scale)
        if mode == "mask":
            if source is None and (tile := primary_cutout(desc, self.context)):
                primary = Ref(self._image(tile, desc.layers[0].uv_tiling or 1.0), "Alpha")
                return _cutout(b, primary, desc.alpha_test)
            return _cutout(b, source, desc.alpha_test) if source else None
        if mode != "blend":
            return None
        opacity = desc.opacity
        if self.family == "decal":
            if (extra := desc.number("DecalDiffuseOpacity")) is not None:
                opacity *= extra
            if desc.stencil:
                opacity *= desc.stencil.opacity
        if source is None:
            if cap:
                return 0.0
            return opacity if opacity < 1.0 else None
        return source if opacity == 1.0 else b.math("MULTIPLY", source, opacity)
