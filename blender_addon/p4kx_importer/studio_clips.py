# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Play the imported action slots together on the armature and facial shape keys."""

from __future__ import annotations

import math

import bpy
from mathutils import Matrix


def _targets(root):
    for obj in root.objects:
        if obj.type == "ARMATURE":
            yield obj
        if obj.type == "MESH" and obj.data.shape_keys:
            yield obj.data.shape_keys


def _clips(target):
    if target.animation_data:
        for track in target.animation_data.nla_tracks:
            if len(track.strips) == 1 and track.strips[0].action:
                yield track.name, track.strips[0]


def names(root):
    """List each imported animation once in its original order."""
    return dict.fromkeys(name for target in _targets(root) for name, _ in _clips(target))


def choose(scene, name):
    """Activate the matching strips and fit the timeline to their combined range."""
    start, end = math.inf, -math.inf
    for target in _targets(scene["p4kx_subject"]):
        clips = dict(_clips(target))
        if not clips:
            continue
        data = target.animation_data
        data.action = None
        if isinstance(target, bpy.types.Object):
            for bone in target.pose.bones:
                bone.matrix_basis = Matrix.Identity(4)
        else:
            for key in target.key_blocks[1:]:
                key.value = 0.0
        if strip := clips.get(name):
            data.action = strip.action
            data.action_slot = strip.action_slot
            start = min(start, strip.action_frame_start)
            end = max(end, strip.action_frame_end)
    if start <= end:
        scene.frame_start = math.floor(start)
        scene.frame_end = math.ceil(end)
        scene.frame_set(scene.frame_start)
