# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Load the verified linear environment for a package presentation."""

from __future__ import annotations

import hashlib
from dataclasses import dataclass

from .manifest_fields import PackageError
from .package_digests import default_receipt, file_sha256, load_expected
from .package_paths import resolve_file, sidecar

FILE = "system-sky.exr"


@dataclass(frozen=True)
class Sky:
    name: str
    star: tuple[float, float, float]


def _linear(channel):
    v = channel / 255.0
    return v / 12.92 if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4


def read(package, document, raw):
    """Check sky identity and the package receipt before opening the EXR."""
    sky = document.get("system_sky")
    if sky is None:
        return None
    if not isinstance(sky, dict) or sky.get("file") != FILE or not isinstance(sky.get("system"), str):
        raise PackageError("Invalid system sky declaration.")
    colour = sky.get("star_srgb", [255, 255, 255])
    if not isinstance(colour, list) or len(colour) != 3 or not all(type(c) is int and 0 <= c <= 255 for c in colour):
        raise PackageError("Invalid system star colour.")
    try:
        receipt = default_receipt(package.root)
        if not receipt or receipt.stat().st_size > 64 * 1024 * 1024:
            raise ValueError("Missing or oversized environment receipt")
        expected = load_expected(receipt)
        path = sidecar(package.root, FILE, 128 * 1024 * 1024)
        if hashlib.sha256(raw).hexdigest() != expected.get("scene.json") or file_sha256(path) != expected.get(FILE):
            raise ValueError("Changed environment or manifest")
    except (ValueError, OSError) as exc:
        raise PackageError(f"Cannot verify the system sky. {exc}") from exc
    return Sky(sky["system"], tuple(map(_linear, colour)))


def load_image(package):
    """Load the package's linear high dynamic range environment."""
    import bpy

    return bpy.data.images.load(str(resolve_file(package.root, FILE)), check_existing=False)
