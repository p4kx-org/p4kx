# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Scene evidence binds fields in the rendered manifest to its own source inventory."""

from pathlib import Path
from typing import Any

import pytest

from p4kx_importer import package
from synthetic import manifest


def scene_manifest() -> dict[str, Any]:
    data = manifest(version="1.25")
    data["scene_provenance"] = {
        "sourceInventory": {
            "sources": [{"id": "s0", "ancestors": [], "storedEncryption": "encrypted"}],
            "uses": [{
                "id": "u0", "source": "s0", "scope": "payload", "role": "conversion",
                "effectiveEncryption": "encrypted", "location": {"type": "opaque"},
            }],
        },
        "fieldOrigins": {
            "/nodes/0/name": {"containsEncryptedSource": True, "sourceSetComplete": False, "sourceUsesRefs": ["u0"]},
            "/nodes/0/path": {"containsEncryptedSource": False, "sourceSetComplete": True, "sourceUsesRefs": []},
            "/nodes/0/translation/0": {"containsEncryptedSource": None, "sourceSetComplete": False, "sourceUsesRefs": []},
        },
        "summary": {"fields": 3, "encrypted": 1, "unencrypted": 1, "unknown": 1, "complete": 1},
    }
    return data


def test_scene_origins_validate_all_three_marker_states_without_changing_scene() -> None:
    data = scene_manifest()
    observed = package.parse_manifest(data, Path("."))
    del data["scene_provenance"]
    ordinary = package.parse_manifest(data, Path("."))
    assert observed == ordinary


@pytest.mark.parametrize("pointer", ["/nodes/10/name", "/nodes/00/name", "/nodes/0/bad~2escape"])
def test_scene_origin_must_address_an_existing_field(pointer: str) -> None:
    data = scene_manifest()
    fields = data["scene_provenance"]["fieldOrigins"]
    fields[pointer] = fields.pop("/nodes/0/name")
    with pytest.raises(package.PackageError, match="field address"):
        package.parse_manifest(data, Path("."))


@pytest.mark.parametrize(("path", "value", "message"), [
    (("sourceInventory", "uses", 0, "role"), "attempted", "contributor references"),
    (("fieldOrigins", "/nodes/0/name", "sourceUsesRefs"), ["missing"], "contributor references"),
    (("fieldOrigins", "/nodes/0/name", "containsEncryptedSource"), False, "marker differs"),
    (("summary", "fields"), 2, "summary"),
    (("summary", "unknown"), False, "summary"),
    (("summary", "complete"), True, "summary"),
])
def test_scene_origins_reject_inconsistent_evidence(
    path: tuple[str | int, ...], value: object, message: str
) -> None:
    data = scene_manifest()
    row = data["scene_provenance"]
    for key in path[:-1]:
        row = row[key]
    row[path[-1]] = value
    with pytest.raises(package.PackageError, match=message):
        package.parse_manifest(data, Path("."))
