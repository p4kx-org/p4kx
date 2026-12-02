# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Validates the optional field-addressed scene evidence in a Blender package."""

from typing import Any

from .manifest_fields import PackageError, read_object
from .source_evidence import SourceEvidence, follows_pointer


def validate(manifest: dict[str, Any]) -> None:
    """Checks scene field addresses, their contributors and the declared summary."""
    value = manifest.get("scene_provenance")
    if value is None:
        return
    section = read_object(value, "scene provenance")
    evidence = SourceEvidence.read(section.get("sourceInventory"), "scene")
    fields = read_object(section.get("fieldOrigins"), "scene field origins")
    counts = {"fields": len(fields), "encrypted": 0, "unencrypted": 0, "unknown": 0, "complete": 0}
    marker_names = {True: "encrypted", False: "unencrypted", None: "unknown"}
    for pointer, origin in fields.items():
        if not isinstance(pointer, str) or not follows_pointer(manifest, pointer):
            raise PackageError(f"A scene field address does not resolve in the manifest: {pointer!r}.")
        evidence.check_origin(origin)
        counts[marker_names[origin["containsEncryptedSource"]]] += 1
        counts["complete"] += origin["sourceSetComplete"]
    summary = read_object(section.get("summary"), "scene provenance summary")
    for name, count in counts.items():
        reported = summary.get(name)
        if type(reported) is not int or reported != count:
            raise PackageError(f"The scene provenance summary must report {count} for {name}.")
