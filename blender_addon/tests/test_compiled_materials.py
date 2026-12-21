# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Receipt integrity, shader fallback and authored light input checks."""

import hashlib
import json
from types import SimpleNamespace

import pytest

from p4kx_importer import compiled, environment, volumes
from p4kx_importer.manifest_fields import PackageError


def package_at(root, parts=None):
    doc = {
        "shader_graphs": compiled.FILE,
        "system_sky": {"system": "test", "file": environment.FILE, "star_srgb": [255, 0, 128]},
        "materials": [{"id": "coat"}],
        "meshes": [{"id": "m0001", "rig": {"surfaces": {"0/1": "coat"}}}],
    }
    if parts is not None:
        doc["meshes"][0]["rig"]["parts"] = parts
    bundle = {"schema": 1, "materials": {}, "graphs": {}, "fallback": {"coat": "missing stage"}}
    raw = json.dumps(doc).encode()
    files = {"scene.json": raw, compiled.FILE: json.dumps(bundle).encode(), environment.FILE: b"linear"}
    rows = []
    for name, data in files.items():
        (root / name).write_bytes(data)
        rows.append({"path": name, "sha256": hashlib.sha256(data).hexdigest()})
    (root / "receipt.json").write_text(json.dumps({"schema": 1, "files": rows}))
    return SimpleNamespace(root=root, warnings=[], material_descriptions={"coat": None}), doc, raw


def test_bindings_and_linear_light_are_bound_to_matching_files(tmp_path):
    package, doc, raw = package_at(tmp_path)
    assert compiled.load(package, doc, raw).surfaces == {"m0001": {"0/1": "coat"}}
    assert "1 material uses" in package.warnings[0]
    assert environment.read(package, doc, raw).star == pytest.approx((1, 0, 0.21586), abs=1e-5)


def test_rig_parts_keep_distinct_paints_and_unpainted_slots(tmp_path):
    parts = [{"palette_id": "p0001"}, {}, {"palette_id": "p0002"}]
    package, doc, raw = package_at(tmp_path, parts)
    package.palettes = dict.fromkeys(("p0001", "p0002"))
    assert compiled.load(package, doc, raw).part_palettes == {
        ("m0001", "0"): "p0001", ("m0001", "2"): "p0002",
    }


@pytest.mark.parametrize("invalid", ["p9999", False, []])
def test_missing_worn_palette_keeps_the_standard_surface(tmp_path, invalid):
    package, doc, raw = package_at(tmp_path, [{"palette_id": invalid}])
    package.palettes = {}
    assert compiled.load(package, doc, raw) is None
    assert "Unknown worn palette" in package.warnings[-1]


@pytest.mark.parametrize("changed", ["scene.json", compiled.FILE, environment.FILE])
def test_edited_assets_cannot_silently_change_a_shader_or_sky(tmp_path, changed):
    package, doc, _ = package_at(tmp_path)
    (tmp_path / changed).write_bytes(b"edited")
    raw = (tmp_path / "scene.json").read_bytes()
    if changed != environment.FILE:
        assert compiled.load(package, doc, raw) is None
        assert package.warnings
    if changed != compiled.FILE:
        with pytest.raises(PackageError):
            environment.read(package, doc, raw)


def test_absent_features_are_inert(tmp_path):
    package = SimpleNamespace(root=tmp_path)
    assert environment.read(package, {}, b"") is None
    assert compiled.load(package, {}, b"") is None


@pytest.mark.parametrize("kind", [0, 1])
def test_fog_requires_an_authored_positive_extent_and_density(kind):
    def present(value):
        return {"state": "present", "value": value}

    size = {axis: present(i) for i, axis in enumerate("xyz", start=1)}
    record = {"sizes": [size], "globalDensity": present(2), "softEdges": present(0.5), "volumeType": present(kind)}
    assert volumes.parse(record) == volumes.Fog((1, 2, 3), bool(kind), 0.2, 0.5)
    assert volumes.parse(dict(record, volumeType=present(9))) is None
    for invalid in [True, float("inf"), float("nan"), -1, 0, "0.5"]:
        assert volumes.parse(dict(record, globalDensity=present(invalid))) is None
    size["y"] = {"state": "missing", "value": 2}
    assert volumes.parse(record) is None
