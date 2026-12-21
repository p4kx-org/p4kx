# Blender import benchmark

## Reproduction

Use an empty absolute scratch folder `$work`, a native Blender executable `$blender` and
Python with `psutil` (7.2.2 here) in the benchmark environment. The extension has no
dependency on the benchmark runner. Run from the repository root in PowerShell.
Build both CLIs with identical release settings and separate Cargo target directories.
The baseline is P4KX 0.5.4 at `fc4469fa9`. Generate the input files once with the
candidate's test kit and use them unchanged for both variants.

```powershell
$env:CARGO_PROFILE_RELEASE_LTO = "false"
$env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = "16"
$env:P4KX_SOURCE_REVISION = (git rev-parse fc4469fa9).Trim()
git archive --format=zip -o "$work/base.zip" fc4469fa9
Expand-Archive "$work/base.zip" "$work/base"
Push-Location "$work/base"
try {
    cargo build --locked --release --target-dir "$work/old" -p p4kx --bin p4kx
} finally {
    Pop-Location
}
cargo build --locked --release --target-dir "$work/new" -p p4kx --bin p4kx
$env:P4KX_BENCHMARK_SIDE = "2048"
cargo run --locked -p p4kx-testkit --example blender_consumer_fixture -- "$work/fixtures"
python blender_addon/tests/benchmark_packages.py --blender $blender `
  --baseline-cli "$work/old/release/p4kx.exe" --baseline-addon "$work/base/blender_addon" `
  --cli "$work/new/release/p4kx.exe" --addon blender_addon `
  --fixtures "$work/fixtures" --output "$work/timed" --runs 5
```

The optional side accepts powers of two from 16 to 4096. Leave it unset for the ordinary
consumer fixtures. The ship reuses a single 2048 × 2048 PNG across six material slots.
The Interior checks mesh sharing. The collision case has a translated frame and 12,288
positions at this size. The rigged Character uses colours, an expression and animation.
All cases use LOD 0. Entities use texture mip 0. The runner uses four Rayon threads
and two Blender threads. It alternates which variant goes first and uses a new package
and a fresh background process per import. Run 0 warms each case and variant.
`timed/report.json` contains all runs and per-column medians excluding warm-up.

Export time includes process startup and publication. Import time starts with package
loading after enabling glTF and ends after the view layer update. It excludes Blender
startup. Phase timers exclude nested timers. Untimed scene work and final evaluation
account for the remaining time. Medians need not sum. Memory covers the whole process,
including startup, using the Windows peak working set or sampled RSS on other systems.
Package bytes sum the files in the exported folder before any renders. Counters measure
complete Python RGBA copies, polygons visited for Solid colours and helper vertices
transformed in Python. Timings are local observations, never CI thresholds.

## Local measurements

Windows x64, Ryzen 9 9950X3D, Blender 5.3.1. All times are medians in milliseconds.
Peak memory is in MiB. Ranges give the minimum and maximum of the five timed imports.

| Case | Export | Import | Import range | Export peak | Import peak | Package bytes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Ship baseline | 121.8 | 515.6 | 441.8–554.3 | 54.2 | 290.8 | 148673 |
| Ship candidate | 124.7 | 423.9 | 376.8–472.8 | 54.1 | 242.9 | 151729 |
| Interior baseline | 128.5 | 432.2 | 422.4–464.4 | 19.7 | 214.3 | 96333 |
| Interior candidate | 125.2 | 424.9 | 413.8–443.3 | 20.0 | 214.4 | 96333 |
| Collision baseline | 98.8 | 445.1 | 406.1–458.4 | 19.1 | 210.9 | 683642 |
| Collision candidate | 102.4 | 429.8 | 409.4–443.0 | 19.4 | 211.8 | 721483 |
| Character baseline | 77.7 | 350.9 | 330.1–363.9 | 17.8 | 207.7 | 16897 |
| Character candidate | 72.9 | 361.7 | 301.8–371.3 | 18.1 | 207.5 | 16897 |

| Case | Validation | glTF | Materials | Solid | Helper creation |
| --- | ---: | ---: | ---: | ---: | ---: |
| Ship baseline | 4.27 | 355.05 | 47.58 | 103.50 | 0.00 |
| Ship candidate | 4.60 | 341.08 | 44.10 | 33.80 | 0.00 |
| Interior baseline | 12.59 | 408.98 | 3.23 | 0.03 | 0.00 |
| Interior candidate | 12.37 | 401.55 | 3.16 | 0.03 | 0.00 |
| Collision baseline | 62.59 | 342.47 | 0.97 | 0.00 | 31.37 |
| Collision candidate | 70.86 | 349.67 | 0.96 | 0.00 | 5.20 |
| Character baseline | 1.73 | 348.55 | 0.00 | 0.00 | 0.00 |
| Character candidate | 1.58 | 359.37 | 0.00 | 0.00 | 0.00 |

| Case | Reads | Bytes copied | Faces | Transformed vertices | Helper meshes | Meshes | Instances |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Ship baseline | 6 | 402653184 | 36 | 0 | 0 | 3 | 5 |
| Ship candidate | 0 | 0 | 0 | 0 | 0 | 3 | 5 |
| Interior baseline | 0 | 0 | 0 | 0 | 0 | 19 | 31 |
| Interior candidate | 0 | 0 | 0 | 0 | 0 | 19 | 31 |
| Collision baseline | 0 | 0 | 0 | 12288 | 1 | 2 | 3 |
| Collision candidate | 0 | 0 | 0 | 0 | 1 | 2 | 3 |
| Character baseline | 0 | 0 | 0 | 0 | 0 | 1 | 0 |
| Character candidate | 0 | 0 | 0 | 0 | 0 | 1 | 0 |

Ship import fell by 17.8% and peak working set by 47.9 MiB. Six 64 MiB buffers
account for 384 MiB of cumulative copies avoided. Those buffers were temporary,
so the change in peak memory is smaller. Solid sampling took 33–35 ms instead of
103–110 ms across the five measured runs. Ship export took 2.9 ms longer at the
median and the package grew by 3,056 bytes.

The Interior and Character are controls without a sampled paint workload. A slower
Interior run during a concurrent build prompted a repeat after all builds and tests
finished. The table shows the isolated series. Import ranges overlap on both controls.
The Character median rose by 10.8 ms, almost entirely inside glTF. Its package size
and operation counts are unchanged. Neither control demonstrates a consistent speedup.

The translated helper would require another 147,456 bytes as uncompressed binary32
triples, before any text encoding. The source companion alone is 666,101 bytes.
Compressing the transformed triples before base64 took 37,612 bytes. The entire
package grew by 37,841 bytes (5.5%). An identity frame reuses the original array
without any transformed payload. The writer declines oversized payloads and the
reader still validates the original mesh and frame. The timing for validation
includes decoding the optional payload. Each variant builds one helper mesh.
Helper creation fell from 31.37 to 5.20 ms. Validation increased by 8.27 ms
and the import peak by 0.9 MiB. The total import ranges overlap.

## Equivalence checks

Run the following with both supported Blender versions. For the other source-built
fixtures see the [consumer procedure](media-fixture-selection.md#rust-exported-synthetic-packages-in-blender).

```powershell
$flags = @("--background", "--factory-startup", "--disable-autoexec", "--threads", "8", "--python-exit-code", "1")
& $blender @flags --python blender_addon/tests/blender_smoke.py
& $blender @flags --python blender_addon/tests/verify_exported_package.py -- "$work/timed/candidate/0"
```

Each paired check clears Blender and loads the same package with derived data disabled,
then enabled. Compare material identity, render method, shader connections, topology,
mesh sharing and instance counts exactly. Maximum absolute differences allowed are
2 × 10⁻⁶ for linear RGBA, 10⁻⁵ m for vertex positions and evaluated bounds, and
1.01/255 per channel for the 320 × 240 CPU ship render. The ship test fails if the
covered path copies a Python pixel buffer or scans polygon areas. The native image
check compares the packed red and opacity decisions to decoded PNG bytes and exercises
reuse and edits. The helper smoke check covers instancing, transforms and malformed indices.

The native checks passed on Windows x64 in Blender 5.2.6 LTS and 5.3.1. All four
synthetic cases matched exactly for the measured values on both runtimes, including
the ship render. Both also passed the ordinary Assembly, livery and animated Character
consumer checks. Importing the four cases with the opposite reader version preserved
the mesh, instance and helper counts in Blender 5.3.1. A separate 4096 × 4096 ship
check on 5.3.1 performed zero full buffer reads and zero Solid polygon visits.
Other operating systems were not exercised locally.

The workspace checks used the following commands. For the full Rust run the test
and Rayon thread counts were both limited to six.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo xtask
Push-Location blender_addon
try { python -m pytest } finally { Pop-Location }
```

Formatting, Clippy and the workspace checks passed. Rust reported 14,117 passed and
969 ignored. The Python suite reported 1,627 passed and two skipped because symbolic
links were unavailable. The ignored Rust tests are outside the default suite.

## Full-resolution ship checks

Export `AEGS_Idris_M` and `AEGS_Javelin` from the local LIVE Archive with
`entity package --lod 0 --texture-mip 0` and the default materials. Run
`benchmark_import.py` in a fresh Blender process per ship. Compare each package
with its cache-free counterpart using `verify_exported_package.compare` and
`geometry_bounds`. The comparison measures Solid colours, vertices and bounds.
It does not measure rendered image differences or speedup.

| Blender 5.3.1 | Meshes | Instances | Textures | Image reads for Solid | Face visits for Solid | Max RGBA difference |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Idris-M | 60 | 242 | 336 | 0 | 0 | 2.98 × 10⁻⁸ |
| Javelin | 31 | 106 | 194 | 0 | 0 | 0 |

Both comparisons gave zero vertex and bounds differences. Image reads count
pixel-buffer transfers to Python. Blender still loads textures for rendering.

## Where the work belongs

Rust can reuse the decoded mip, indexed triangles and helper frame at export time.
Keep the [versioned cache](blender-package.md) optional. The existing Solid swatch
takes precedence. DDS, missing inputs, changed files, ambiguous slots, unsupported
material recipes and exhausted budgets continue through the ordinary calculations.
Rust plans face samples before texture export, then retains just the requested
atlas pixels when that costs less than keeping the entire image. Grids and exact
samples share a 128 MiB limit per package. This covers retained pixel data.
Temporary decoding buffers, mesh data and Blender's own images are additional.

Blender retains node creation, fallback sampling of edited images, animation, live
visibility, camera framing, exposure metering and rendering. Those depend on the
current scene and can change after import.
