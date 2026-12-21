# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Run in factory-startup Blender with one or more game-shader package directories."""

import sys
from collections import Counter
from pathlib import Path

import bpy

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from p4kx_importer import package
from p4kx_importer.compiled.material import _palette, apply
from p4kx_importer.materials import ImageCache


def bindings(source):
    for mesh in source.meshes.values():
        for slot in mesh.materials:
            if slot.material:
                yield slot.material, mesh.palette_id
        for key, material in source.programs.surfaces.get(mesh.id, {}).items():
            part = key.partition("/")[0]
            yield material, source.programs.part_palettes.get((mesh.id, part))


def verify_skin(source, description, binding, images):
    cosmetics = {
        "TexSlot5": "BlemishMaskMap",
        "TexSlot9": "TattooMap",
        "TexSlot10": "BlemishIDMap",
        "TexSlot13": "MakeupLayer1MaskMap",
        "TexSlot14": "MakeupLayer2MaskMap",
        "TexSlot15": "MakeupLayer3MaskMap",
    }
    for slot in description.textures:
        name = cosmetics.get(slot.slot)
        if name is None or name not in binding.textures:
            continue
        assert binding.textures[name] == slot.texture
        texture = source.textures[slot.texture]
        image = images.get(slot.texture)
        assert image.colorspace_settings.name == "Non-Color"
        if texture.alpha == "opacity":
            assert image.alpha_mode == "CHANNEL_PACKED"


def verify_surface(source, identifier, palette, images):
    plan, binding = source.programs.bind(identifier)
    graph = plan.graph
    for item in graph.inputs:
        if item.input_class == "palette_entry":
            assert palette is not None, (identifier, item.name)
            value = _palette(palette, item)
            if item.part == "gloss":
                assert 0.0 <= value <= 1.0, value

    material = bpy.data.materials.new(identifier)
    try:
        material.use_nodes = True
        description = source.material_descriptions[identifier]
        assert apply(source, images, material, description, palette), source.warnings
        shader = next(n for n in material.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
        if graph.family == "HumanSkin_V2":
            verify_skin(source, description, binding, images)
        if graph.family == "Eye" and "DiffuseTex" in binding.textures:
            eye = binding.textures["DiffuseTex"]
            if source.textures[eye].alpha == "opacity":
                assert images.get(eye).alpha_mode == "CHANNEL_PACKED"
            tint = binding.values.get("IrisColor")
            if tint and max(tint) != min(tint):
                assert any(n.type == "HUE_SAT" and n.inputs["Fac"].is_linked for n in material.node_tree.nodes)
            assert not shader.inputs["Alpha"].is_linked
        if graph.family == "HairPBR":
            if graph.lighting_type == "hair" and "OpacityMap" in binding.textures:
                assert shader.inputs["Alpha"].is_linked
                assert not shader.inputs["Normal"].is_linked
                if "normal" in graph.outputs:
                    assert shader.inputs["Tangent"].is_linked
            if graph.lighting_type == "glass" and "transmission" in graph.outputs:
                assert shader.inputs["Alpha"].is_linked
                assert shader.inputs["Transmission Weight"].default_value == 0.0
        elif graph.lighting_type == "glass":
            assert shader.inputs["Transmission Weight"].default_value == 1.0
    finally:
        bpy.data.materials.remove(material)


def verify(folder):
    source = package.load_package(folder)
    assert source.programs is not None, source.warnings
    images = ImageCache(source)
    slots = Counter(bindings(source))
    translated = 0
    for (identifier, palette_id), count in slots.items():
        if identifier in source.programs.materials:
            verify_surface(source, identifier, source.palettes.get(palette_id), images)
            translated += count
    assert translated > 0
    print(f"{folder.name} verified {translated} translated slots, {slots.total() - translated} standard", flush=True)


if __name__ == "__main__":
    for directory in sys.argv[sys.argv.index("--") + 1:]:
        verify(Path(directory))
        bpy.ops.wm.read_factory_settings(use_empty=True)
