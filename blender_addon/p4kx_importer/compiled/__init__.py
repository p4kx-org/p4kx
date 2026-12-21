# SPDX-License-Identifier: MIT OR Apache-2.0
# SPDX-FileCopyrightText: 2026 the P4KX contributors

"""Receipt-checked compiled materials."""

from __future__ import annotations

import hashlib
import json
from dataclasses import dataclass, field, replace

from ..package_digests import default_receipt, load_expected
from ..manifest_fields import PackageError
from ..package_paths import sidecar
from .shader_graph import VECTOR, Op, Ref, parse_graph
from .shader_graph_plan import GraphPlan, MaterialBinding, plan_graph

FILE = "shader-graphs.json"
_MAX_BYTES = 64 * 1024 * 1024
_MAX_OPERATIONS = 32768


@dataclass
class Programs:
    """Share validated plans across mesh instances in one package."""

    graphs: dict
    materials: dict
    expected: dict
    part_palettes: dict[tuple[str, str], str]
    surfaces: dict = field(default_factory=dict)
    plans: dict[str, GraphPlan] = field(default_factory=dict)
    groups: dict = field(default_factory=dict)
    trees: dict = field(default_factory=dict)
    interfaces: dict = field(default_factory=dict)
    images: dict = field(default_factory=dict)

    def bind(self, identifier):
        record = self.materials[identifier]
        if not isinstance(record, dict):
            raise ValueError("Invalid shader record")
        key = record["variant"]
        if not isinstance(key, str) or not isinstance(record["parameters"], dict) or not isinstance(record["textures"], dict):
            raise ValueError("Invalid shader binding")
        if key not in self.plans:
            graph = parse_graph(self.graphs[key])
            if graph.variant_key != key or len(key) != 16 or not all(c in "0123456789abcdef" for c in key):
                raise ValueError("Invalid shader identity")
            if len(graph.ops) + sum(len(r.ops) for r in graph.regions) > _MAX_OPERATIONS:
                raise ValueError("Oversized shader graph")
            self.plans[key] = plan_graph(_strand_surface(graph))
        return self.plans[key], MaterialBinding(key, record["parameters"], record["textures"])


def _strand_surface(graph):
    if graph.family.casefold() != "hairpbr" or graph.lighting_type != "hair":
        return graph
    outputs = graph.outputs.copy()
    if any(item.name == "MatDifColor" and item.value_type == VECTOR for item in graph.inputs):
        # Character assembly evaluates melanin, tint and dye into Diffuse.
        outputs["albedo"] = Ref("input", "MatDifColor")
    maps = [op for op in graph.ops if op.texture == "OpacityMap" and op.op in ("sample", "sample_level")]
    ops = graph.ops
    if len(maps) == 1 and "discard" in outputs and "alpha" not in outputs:
        # Cycles filters strand coverage itself. The discard mip is for binary alpha testing.
        sample = maps[0]
        channel = "p4kx_strand_coverage"
        if all(op.id != channel for op in ops):
            ops = tuple(replace(op, op="sample", args=op.args[:1]) if op is sample else op for op in ops)
            ops += (Op(channel, "separate", (Ref("op", sample.id, "color"),)),)
            del outputs["discard"]
            outputs["alpha"] = Ref("op", channel, "x")
    return replace(graph, ops=ops, outputs=outputs)


def load(package, document, raw):
    """Read only the declared sidecar of an intact package."""
    if document.get("shader_graphs") != FILE:
        return None
    try:
        receipt = default_receipt(package.root)
        if not receipt or receipt.stat().st_size > _MAX_BYTES:
            raise ValueError("Missing or oversized shader receipt")
        expected = load_expected(receipt)
        if hashlib.sha256(raw).hexdigest() != expected.get("scene.json"):
            raise ValueError("Edited scene")
        path = sidecar(package.root, FILE, _MAX_BYTES)
        data = path.read_bytes()
        if hashlib.sha256(data).hexdigest() != expected.get(FILE):
            raise ValueError("Edited shader sidecar")
        bundle = json.loads(data)
        if not isinstance(bundle, dict) or type(bundle.get("schema")) is not int or bundle["schema"] != 1:
            raise ValueError("Unknown shader schema")
        if not all(isinstance(bundle.get(k), dict) for k in ("graphs", "materials", "fallback")):
            raise ValueError("Invalid shader bundle")
        if len(bundle["graphs"]) > len(package.material_descriptions):
            raise ValueError("Too many shader graphs")
        if bundle["fallback"]:
            count = len(bundle["fallback"])
            subject = "1 material uses" if count == 1 else f"{count} materials use"
            package.warnings.append(f"{subject} standard shaders. See {FILE} for details.")
        part_palettes = {}
        surfaces = {}
        for mesh in document.get("meshes", []):
            rig = mesh.get("rig")
            if isinstance(rig, dict):
                slots = rig.get("surfaces", {})
                if not isinstance(slots, dict) or not all(isinstance(v, str) for v in slots.values()):
                    raise ValueError("Invalid rig surface bindings")
                surfaces[mesh["id"]] = slots
                parts = rig.get("parts", [])
                if not isinstance(parts, list) or not all(isinstance(part, dict) for part in parts):
                    raise ValueError("Invalid rig parts")
                for index, part in enumerate(parts):
                    key = part.get("palette_id")
                    if key is not None:
                        if not isinstance(key, str) or key not in package.palettes:
                            raise ValueError("Unknown worn palette")
                        part_palettes[mesh["id"], str(index)] = key
        return Programs(bundle["graphs"], bundle["materials"], expected, part_palettes, surfaces)
    except (OSError, ValueError, RecursionError, PackageError) as error:
        package.warnings.append(f"Using standard materials. {error}")
        return None
