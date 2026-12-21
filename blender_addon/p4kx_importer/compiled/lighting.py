# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Light translated surface outputs with the Blender Principled BSDF."""

from .shader_graph import VECTOR


def finish(tree, plan, connect):
    """Connect linear albedo, specular F0, smoothness and coverage to a surface."""
    nodes, links = tree.nodes, tree.links
    outputs = plan.outputs
    shader = nodes.new("ShaderNodeBsdfPrincipled")
    shader.label = f"P4KX {plan.graph.lighting_type}"
    result = nodes.new("ShaderNodeOutputMaterial")
    links.new(shader.outputs[0], result.inputs["Surface"])

    def scalar(operation, x, y=None):
        node = nodes.new("ShaderNodeMath")
        node.operation = operation
        for port, operand in zip(node.inputs, (x, y)):
            if isinstance(operand, str):
                connect(outputs[operand], port)
            elif isinstance(operand, float):
                port.default_value = operand
            elif operand is not None:
                links.new(operand, port)
        return node.outputs[0]

    def vector(name, target):
        if name in outputs:
            source = outputs[name]
            port = shader.inputs[target]
            if source.kind == "const" and port.type == "RGBA":
                rgb = source.value
                port.default_value = (*(rgb if isinstance(rgb, (list, tuple)) else (rgb,) * 3), 1.0)
            else:
                connect(source, port, VECTOR)

    hair_cap = (
        plan.graph.family.casefold() == "hairpbr"
        and plan.graph.lighting_type == "glass"
        and "transmission" in outputs
        and "albedo" in outputs
    )
    hair = plan.graph.lighting_type == "hair"
    if hair_cap:
        # Scalp and beard caps store premultiplied albedo and inverse coverage.
        alpha = scalar("SUBTRACT", 1.0, "transmission")
        straight = nodes.new("ShaderNodeVectorMath")
        straight.operation = "DIVIDE"
        connect(outputs["albedo"], straight.inputs[0], VECTOR)
        links.new(alpha, straight.inputs[1])
        links.new(straight.outputs[0], shader.inputs["Base Color"])
    else:
        alpha = "alpha" if "alpha" in outputs else 1.0
        vector("albedo", "Base Color")
    if hair:
        # The hair pass encodes the strand direction in the normal output.
        vector("normal", "Tangent")
        shader.inputs["Anisotropic"].default_value = 0.55
    else:
        vector("normal", "Normal")
    vector("emission", "Emission Color")
    shader.inputs["Emission Strength"].default_value = 1.0 if "emission" in outputs else 0.0
    if "smoothness" in outputs:
        links.new(scalar("SUBTRACT", 1.0, "smoothness"), shader.inputs["Roughness"])
    if hair and "reflectance" in outputs:
        # Strand reflectance is a specular weight, not the dielectric F0.
        connect(outputs["reflectance"], shader.inputs["Specular IOR Level"])
    elif "reflectance" in outputs:
        split = nodes.new("ShaderNodeSeparateXYZ")
        connect(outputs["reflectance"], split.inputs[0], VECTOR)
        x, y, z = split.outputs
        peak = scalar("MAXIMUM", scalar("MAXIMUM", x, y), z)
        root = scalar("SQRT", scalar("MINIMUM", peak, 0.99))
        ior = scalar("DIVIDE", scalar("ADD", 1.0, root), scalar("SUBTRACT", 1.0, root))
        links.new(ior, shader.inputs["IOR"])
        ratio = nodes.new("ShaderNodeVectorMath")
        ratio.operation = "DIVIDE"
        connect(outputs["reflectance"], ratio.inputs[0], VECTOR)
        links.new(peak, ratio.inputs[1])
        links.new(ratio.outputs[0], shader.inputs["Specular Tint"])
    if "discard" in outputs:
        links.new(scalar("MULTIPLY", alpha, scalar("SUBTRACT", 1.0, "discard")), shader.inputs["Alpha"])
    elif isinstance(alpha, str):
        connect(outputs[alpha], shader.inputs["Alpha"])
    elif hair_cap:
        links.new(alpha, shader.inputs["Alpha"])
    if "coat" in outputs:
        connect(outputs["coat"], shader.inputs["Coat Weight"])
    if "cloth" in outputs:
        connect(outputs["cloth"], shader.inputs["Sheen Weight"])
    if plan.graph.lighting_type == "glass" and not hair_cap:
        shader.inputs["Transmission Weight"].default_value = 1.0
    elif plan.graph.lighting_type == "skin":
        shader.inputs["Subsurface Weight"].default_value = 0.3
    elif plan.graph.lighting_type == "unlit":
        shader.inputs["Base Color"].default_value = (0, 0, 0, 1)
        shader.inputs["Specular IOR Level"].default_value = 0.0
