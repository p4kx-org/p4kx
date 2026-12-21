# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Create an isolated presentation scene for a package."""

from __future__ import annotations

import math

import bpy
from mathutils import Vector

from . import character_surface, studio_camera
from .importer import ImportResult, import_package
from .package import Package, PackageError, blender_name

ENVIRONMENT = "P4KX Environment"
SKY_MIX = "P4KX Sky Mix"
ILLUMINATION = "P4KX Illumination"
BACKDROP = "P4KX Backdrop"
VISIBLE_SKY = "P4KX Camera Sky"
SUN = "P4KX Star"
FILL = "P4KX Fill"
RIM = "P4KX Rim"


def active(context: bpy.types.Context) -> bool:
    """Return whether the current scene contains the package collection."""
    root = context.scene.get("p4kx_subject")
    return isinstance(root, bpy.types.Collection) and root.name in context.scene.collection.children


def _world(scene: bpy.types.Scene) -> None:
    world = bpy.data.worlds.new("P4KX Sky")
    scene.world = world
    tree = world.node_tree
    if tree is None:
        world.use_nodes = True
        tree = world.node_tree
    tree.nodes.clear()

    def node(kind, name, x, y):
        item = tree.nodes.new(kind)
        item.name = name
        item.location = (x, y)
        return item

    sky = node("ShaderNodeTexEnvironment", ENVIRONMENT, -800, 200)
    choice = node("ShaderNodeMixRGB", SKY_MIX, -500, 200)
    choice.inputs[0].default_value = 0.0
    choice.inputs[1].default_value = (0.25, 0.32, 0.45, 1.0)
    tree.links.new(sky.outputs["Color"], choice.inputs[2])
    light = node("ShaderNodeBackground", ILLUMINATION, -200, 200)
    tree.links.new(choice.outputs[0], light.inputs["Color"])
    visible = node("ShaderNodeMixRGB", VISIBLE_SKY, -500, -100)
    visible.inputs[0].default_value = 0.0
    visible.inputs[1].default_value = (0.012, 0.019, 0.035, 1.0)
    tree.links.new(sky.outputs["Color"], visible.inputs[2])
    background = node("ShaderNodeBackground", BACKDROP, -200, -100)
    tree.links.new(visible.outputs[0], background.inputs["Color"])
    rays = node("ShaderNodeLightPath", "Camera rays", -200, 500)
    mix = node("ShaderNodeMixShader", "Visible background", 100, 200)
    tree.links.new(rays.outputs["Is Camera Ray"], mix.inputs[0])
    tree.links.new(light.outputs[0], mix.inputs[1])
    tree.links.new(background.outputs[0], mix.inputs[2])
    output = node("ShaderNodeOutputWorld", "Sky output", 350, 200)
    tree.links.new(mix.outputs[0], output.inputs["Surface"])


def _lamp(scene, role, direction, colour, power, angle):
    light = bpy.data.lights.new(role, "SUN")
    light.energy = power
    light.color = colour
    light.angle = math.radians(angle)
    lamp = bpy.data.objects.new(role, light)
    lamp["p4kx_light"] = role
    lamp.rotation_euler = (-Vector(direction)).to_track_quat("-Z", "Y").to_euler()
    scene.collection.objects.link(lamp)


def _lighting(scene, package):
    _world(scene)
    sky = package.system_sky
    if sky:
        from . import environment

        scene.world.name = f"P4KX {sky.name}"
        nodes = scene.world.node_tree.nodes
        nodes[ENVIRONMENT].image = environment.load_image(package)
        nodes[SKY_MIX].inputs[0].default_value = 1.0
        nodes[VISIBLE_SKY].inputs[0].default_value = 1.0
        nodes[BACKDROP].inputs["Strength"].default_value = 3.0
    _lamp(scene, SUN, (-0.8, 1.0, 1.4), sky.star if sky else (1.0, 0.88, 0.74), 4.5 if sky else 3.2, 4)
    _lamp(scene, FILL, (1.0, 0.8, 0.4), (0.64, 0.8, 1.0), 0.72 if sky else 1.1, 45)
    _lamp(scene, RIM, (0.4, -1.0, 0.6), (0.7, 0.86, 1.0), 1.5 if sky else 2.4, 12)


def _prepare(context, package: Package, result: ImportResult):
    scene = context.scene
    character = any(mesh.rig and mesh.rig.body for mesh in package.meshes.values())
    scene.render.engine = "CYCLES"
    scene.cycles.samples = 64
    scene.cycles.transparent_max_bounces = 32
    scene.cycles.use_denoising = True
    scene.render.resolution_x, scene.render.resolution_y = (1200, 1600) if character else (1920, 1080)
    scene.view_settings.view_transform = "AgX"
    _lighting(scene, package)
    if character:
        scene.view_settings.exposure = 0.7
        materials = {mat for obj in result.root.objects if obj.type == "MESH" for mat in obj.data.materials}
        for material in materials:
            if material:
                character_surface.finish(material)
    data = bpy.data.cameras.new("P4KX Camera")
    camera = bpy.data.objects.new(data.name, data)
    scene.collection.objects.link(camera)
    scene.camera = camera
    scene["p4kx_subject"] = result.root
    scene["p4kx_character"] = character
    objects = result.root.objects
    first = next((i for i, obj in enumerate(objects) if obj.type == "MESH" or obj.instance_collection), 0)
    scene.p4kx_part = next(
        (i for i, obj in enumerate(objects) if obj.type == "MESH" and obj.data.shape_keys), first,
    )
    context.view_layer.update()
    studio_camera.frame(context, camera, "BODY" if character else "SHIP")
    studio_camera.show(context, camera)


def present(context: bpy.types.Context, package: Package, **options) -> ImportResult:
    """Import into a fresh scene, restoring the active scene on failure."""
    if context.window is None:
        raise PackageError("A Blender window is required for a presentation scene.")
    previous = context.window.scene
    scene = bpy.data.scenes.new(blender_name(f"P4KX {package.entity_name}"))
    try:
        context.window.scene = scene
        result = import_package(context, package, **options)
        _prepare(context, package, result)
        return result
    except Exception:
        context.window.scene = previous
        bpy.data.scenes.remove(scene)
        raise
