# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Coverage of static material surfaces in a Blender package."""

from __future__ import annotations

from .graph_spec import GraphBuilder, Ref
from .material_model import BLACK, WHITE, MaterialDesc
from .material_surface import BuildContext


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
            if image is None or self.context.texture_alpha.get(image.texture) != "opacity":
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
            if not desc.textures:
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

    def _primary_alpha(self) -> Ref | None:
        """Reuses the sole primary layer's diffuse opacity when the parent has no coverage map."""
        desc = self.context.materials.get(self.desc.id, self.desc)
        if (
            desc.shader.casefold() != "hardsurface"
            or not 0.0 < desc.alpha_test <= 1.0
            or len(desc.layers) != 1
            or desc.layer_shares not in (None, (1.0,))
            or desc.stencil
            or "STENCIL_MAP" in desc.gen_mask
            or any(slot.usage in {"diffuse", "mask", "stencil", "blend"} for slot in desc.textures)
        ):
            return None
        layer = desc.layers[0]
        if layer.name.casefold() != "primary" or not layer.material:
            return None
        source = self.context.materials.get(layer.material)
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
            or self.context.texture_alpha.get(slot.texture) != "opacity"
            or (self.context.loadable is not None and not self.context.loadable(slot.texture))
        ):
            return None
        return Ref(self._image(slot, layer.uv_tiling or 1.0), "Alpha")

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
            if source is None and (primary := self._primary_alpha()):
                # An alpha at the cutoff survives, including 1.0 on fully opaque texels.
                return b.math("SUBTRACT", 1.0, b.math("LESS_THAN", primary, desc.alpha_test))
            return b.math("GREATER_THAN", source, desc.alpha_test) if source else None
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
