# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Open a completed package with the enabled Blender extension."""

import sys

import bpy


def show_error(message):
    """Report a missing extension or failed import in the new window."""
    if bpy.app.background:
        raise RuntimeError(message)

    def draw(menu, context):
        menu.layout.label(text=message)

    bpy.context.window_manager.popup_menu(draw, title="P4KX", icon="ERROR")


operator = bpy.ops.import_scene.p4kx_package
try:
    if "presentation" in operator.get_rna_type().properties:
        operator(filepath=sys.argv[-1], presentation=True)
    else:
        show_error("Update the P4KX Package Importer extension.")
except KeyError:
    show_error("Install and enable the P4KX Package Importer extension.")
except RuntimeError as error:
    show_error(str(error))
