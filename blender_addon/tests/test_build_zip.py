# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Tests of the add-on zip builder."""

from __future__ import annotations

import tomllib
import zipfile
from pathlib import Path
from unittest.mock import patch

import build_zip

ROOT = Path(__file__).resolve().parents[1]


def test_zip_holds_the_addon_at_its_root_and_is_reproducible(tmp_path: Path) -> None:
    class WindowsEntry(zipfile.ZipInfo):
        def __init__(self, *args, **kwargs):
            super().__init__(*args, **kwargs)
            self.create_system = 0

    first = build_zip.build_zip(tmp_path / "a")
    with patch.object(zipfile, "ZipInfo", WindowsEntry):
        second = build_zip.build_zip(tmp_path / "b")
    assert first.read_bytes() == second.read_bytes()
    with zipfile.ZipFile(first) as archive:
        names = archive.namelist()
        assert all(entry.create_system == 3 for entry in archive.infolist())
        assert all(entry.external_attr == 0o644 << 16 for entry in archive.infolist())
    assert "blender_manifest.toml" in names
    assert "__init__.py" in names
    assert "glb-json-budget.bytes" in names
    with zipfile.ZipFile(first) as archive:
        notice = archive.read("LICENSE-exposure.txt").decode("utf-8")
        assert "Copyright (c) 2026 Diogo Trindade" in notice
        assert "Permission is hereby granted" in notice
    assert names == sorted(names)
    assert not any("__pycache__" in name for name in names)


def test_members_sort_by_archive_name_on_every_host(tmp_path: Path) -> None:
    names = ["Z.py", "a.py", "module.py", "module/item.py"]
    for name in reversed(names):
        path = tmp_path / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.touch()
    assert [path.relative_to(tmp_path).as_posix() for path in build_zip.addon_files(tmp_path)] == names


def test_the_manifest_states_the_supported_blender_version() -> None:
    manifest = tomllib.loads((ROOT / "p4kx_importer" / "blender_manifest.toml").read_text("utf-8"))
    assert manifest["type"] == "add-on"
    assert manifest["blender_version_min"] == "5.2.0"
    assert manifest["id"] == "p4kx_importer"


def test_every_python_file_carries_the_spdx_header() -> None:
    for path in ROOT.rglob("*.py"):
        if "__pycache__" in path.parts or ".venv" in path.parts:
            continue
        lines = path.read_text("utf-8").splitlines()
        if path == ROOT / "p4kx_importer" / "exposure.py" or (
            path.parent == ROOT / "p4kx_importer" / "compiled"
            and path.stem in {"graph_emit", "graph_emit_mip", "graph_emit_pixel", "graph_layout",
                              "shader_graph", "shader_graph_plan", "mip_chain"}
        ):
            assert lines[:3] == [
                "# SPDX-License-Identifier: MIT",
                "# SPDX-FileCopyrightText: 2026 Diogo Trindade",
                "# SPDX-FileCopyrightText: 2026 the P4KX contributors",
            ]
            continue
        assert lines[:2] == [
            "# SPDX-License-Identifier: MIT OR Apache-2.0",
            "# SPDX-FileCopyrightText: 2026 the P4KX contributors",
        ], path
