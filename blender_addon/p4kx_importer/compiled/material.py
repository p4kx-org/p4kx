# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Connect translated material stages to package textures and Blender lighting."""

from __future__ import annotations

from ..package_digests import file_sha256
from .graph_layout import arrange
from .shader_graph import FLOAT, VECTOR
from .shader_graph_plan import PALETTE_ENTRY_CHANNELS, RENDER_TO_TEXTURE, TranslationRefused, check_binding

PARALLAX = "P4KX Parallax depth"


def _palette(palette, item):
    if item.part == "glass":
        return palette.glass
    if item.part == "decal":
        return palette.decal[item.entry - 1]
    entry = palette.entry(PALETTE_ENTRY_CHANNELS[item.entry])
    return {"diffuse": entry.tint, "specular": entry.specular, "gloss": entry.smoothness}[item.part]


def _parts(palette):
    if not palette:
        return None
    parts = {"diffuse", "specular", "gloss"}
    if palette.decal is not None:
        parts.add("decal")
    return {"palette": {"glass"}, **dict.fromkeys(PALETTE_ENTRY_CHANNELS.values(), parts)}


def _image(package, images, key, description):
    programs = package.programs
    if key == RENDER_TO_TEXTURE:
        import bpy

        identity = (key, description.id)
        if identity not in programs.images:
            image = bpy.data.images.new(f"P4KX Display {description.id}", 1, 1, alpha=True)
            image.generated_color = (0.0, 0.0, 0.0, 0.0)
            image.alpha_mode = "STRAIGHT"
            programs.images[identity] = image
            package.warnings.append(f"{description.id} has a blank runtime display. Replace {image.name} to show an image.")
        return programs.images[identity]
    if key not in programs.images:
        texture = package.textures[key]
        if file_sha256(package.root / texture.file) != programs.expected.get(texture.file):
            raise ValueError(f"Modified shader image {key}")
        image = images.get(key)
        if image is None:
            raise ValueError(f"Cannot load shader image {key}")
        programs.images[key] = image
    return programs.images[key]


def _iris_samples(tree, plan, binding, samples):
    tint = binding.values.get("IrisColor")
    if plan.graph.family.casefold() != "eye" or not tint or max(tint) == min(tint):
        return {}
    # Keep the value of the iris texture and let the shader supply its hue.
    colours = {}
    reads = {
        port.source.value for stage in plan.stages for port in stage.inputs
        if port.source.kind == "sample" and port.source.index == 0
    }
    for sample in plan.samples:
        if sample.op.texture == "DiffuseTex" and sample.op.id in reads:
            image = samples[sample.op.id]
            hsv = tree.nodes.new("ShaderNodeHueSaturation")
            hsv.inputs["Saturation"].default_value = 0.0
            tree.links.new(image.outputs[0], hsv.inputs["Color"])
            tree.links.new(image.outputs[1], hsv.inputs["Fac"])
            colours[sample.op.id] = hsv.outputs[0]
    return colours


def _wire(tree, plan, binding, groups, textures, palette):
    from .graph_emit import UV_LAYERS, set_socket_value
    from .graph_emit_mip import ensure_mip_group
    from .lighting import finish

    nodes, links = tree.nodes, tree.links
    nodes.clear()
    stages = []
    for group in groups:
        node = nodes.new("ShaderNodeGroup")
        node.node_tree = group
        stages.append(node)
    samples = {}
    for sample in plan.samples:
        image = textures[sample.op.texture]
        if sample.level is None:
            node = nodes.new("ShaderNodeTexImage")
            node.image = image
        else:
            node = nodes.new("ShaderNodeGroup")
            node.node_tree = ensure_mip_group(image)
        node.label = sample.op.label or sample.op.texture
        samples[sample.op.id] = node
    irises = _iris_samples(tree, plan, binding, samples)
    attributes = {}
    inputs = {item.name: item for item in plan.graph.inputs}

    def connect(source, socket, kind=FLOAT):
        if source.kind == "const":
            set_socket_value(socket, source.value, kind)
        elif source.kind == "data":
            item = inputs[source.value]
            value = _palette(palette, item) if item.input_class == "palette_entry" else binding.values[item.name]
            if item.name == "PomDisplacement" and kind == FLOAT:
                depth = nodes.get(PARALLAX)
                if depth is None:
                    depth = nodes.new("ShaderNodeValue")
                    depth.name = depth.label = PARALLAX
                    set_socket_value(depth.outputs[0], value, kind)
                links.new(depth.outputs[0], socket)
            else:
                set_socket_value(socket, value, kind)
        elif source.kind == "stage":
            links.new(stages[source.value].outputs[source.index], socket)
        elif source.kind == "sample":
            output = samples[source.value].outputs[source.index]
            links.new(irises.get(source.value, output) if source.index == 0 else output, socket)
        elif source.kind == "attribute":
            if source.value not in attributes:
                uv = nodes.new("ShaderNodeUVMap")
                uv.uv_map = UV_LAYERS[source.value]
                attributes[source.value] = uv
            links.new(attributes[source.value].outputs[0], socket)
        else:
            raise ValueError("Unsupported shader source")

    for stage, node in zip(plan.stages, stages, strict=True):
        for index, port in enumerate(stage.inputs):
            connect(port.source, node.inputs[index], port.value_type)
    for sample in plan.samples:
        connect(sample.uv, samples[sample.op.id].inputs[0], VECTOR)
        if sample.level is not None:
            connect(sample.level, samples[sample.op.id].inputs[1])
    finish(tree, plan, connect)
    arrange(tree)


def apply(package, images, material, description, palette):
    """Build a complete material or ask the caller to rebuild its standard graph."""
    from .graph_emit import ensure_graph_groups

    programs = package.programs
    if programs is None or description.id not in programs.materials:
        return False
    try:
        plan, binding = programs.bind(description.id)
        check_binding(plan.graph, binding, _parts(palette))
        textures = {
            item.name: _image(package, images, binding.textures[item.name], description)
            for item in plan.graph.inputs if item.input_class in ("engine_texture", "texture")
        }
        if binding.variant_key not in programs.groups:
            programs.groups[binding.variant_key] = ensure_graph_groups(
                plan, lambda item: textures[item.name], programs.trees, programs.interfaces,
            )
        _wire(material.node_tree, plan, binding, programs.groups[binding.variant_key], textures, palette)
        material["p4kx_shader_variant"] = binding.variant_key
        material["p4kx_spirv_hash"] = plan.graph.spirv_hash
        return True
    except (TranslationRefused, ValueError, KeyError, TypeError, IndexError, RuntimeError,
            OSError, AttributeError, ArithmeticError) as error:
        message = f"{description.id} uses its standard material. {error}"
        if message not in package.warnings:
            package.warnings.append(message)
        return False


def apply_rig(package, mesh, objects, images):
    """Keep the original GLB material whenever building a translated copy fails."""
    import bpy

    surfaces = package.programs.surfaces.get(mesh.id, {})
    replacements = {}
    for obj in objects:
        if obj.type != "MESH":
            continue
        for slot in obj.material_slots:
            original = slot.material
            if original is None:
                continue
            key = original.get("p4kx_surface")
            if not isinstance(key, str):
                continue
            description = package.material_descriptions.get(surfaces.get(key))
            if description is None or description.id not in package.programs.materials:
                continue
            if original not in replacements:
                candidate = original.copy()
                palette_id = package.programs.part_palettes.get((mesh.id, key.partition("/")[0]))
                if apply(package, images, candidate, description, package.palettes.get(palette_id)):
                    candidate["p4kx_material"] = description.id
                    replacements[original] = candidate
                else:
                    bpy.data.materials.remove(candidate)
                    replacements[original] = original
            slot.material = replacements[original]
