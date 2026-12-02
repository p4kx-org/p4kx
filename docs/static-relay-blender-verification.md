# Static relay placement in Blender

Use the same checkout for the fixture generator, P4KX CLI and Blender add-on.
The four-entry fixture is synthetic and requires no installed game archive or key.
Its only port authors `noRotation = true`. Two translated helpers apply rotations
about different axes, so translation-only placement leaves the fuse incorrectly oriented.

Use the [isolated verification profile](media-fixture-selection.md#rust-exported-synthetic-packages-in-blender).
Set `$p4kx` and `$blender` to the built P4KX executable and a native Blender 5.2 LTS executable.
Generate the fixtures in a new absolute directory if they are not already prepared.

```powershell
cargo run --locked -p p4kx-testkit --example blender_consumer_fixture -- $fixtures
```

Keep the archive, source listings and package in the private verification directory.
Check each command's exit status before proceeding.

```powershell
$relayArchive = Join-Path $fixtures 'relay.p4k'
$relayCheck = Join-Path $verificationRoot 'relay'
$relayRecords = Join-Path $relayCheck 'records'
$relayModel = Join-Path $relayCheck 'source-model.json'
$relayPackage = Join-Path $relayCheck 'package'
[void][IO.Directory]::CreateDirectory($relayCheck)
& $p4kx verify $relayArchive --json
& $p4kx dcb export $relayArchive --filter 'entities/test_relay' --format json --out $relayRecords
& $p4kx model info $relayArchive 'Data/objects/test/relay.cgf' --json |
    Set-Content -LiteralPath $relayModel -Encoding utf8
& $p4kx entity package $relayArchive TEST_Relay --lod 0 --out $relayPackage --json
$relayRecord = Join-Path $relayRecords 'entities/test_relay.json'
& $blender --background --factory-startup --offline-mode --disable-autoexec --threads 1 `
    --python-exit-code 1 --python-expr 'import sys; sys.dont_write_bytecode = True' `
    --python blender_addon/tests/blender_static_relay_package.py -- $relayPackage $relayModel $relayRecord $relayArchive `
    --renders (Join-Path $relayCheck 'renders')
```

The verifier reads the authored port flag and composes the two original model helper
matrices independently of the package. It verifies the import receipt and the evaluated
fuse's hierarchy, drawable mesh, parent-relative affine and world affine. Its
translation-only control runs through the same importer in an empty scene using
an in-memory replacement rotation. The control keeps the same translation and
must differ in orientation. The verifier hashes all input files before and after import
and reports the Blender build.

The optional `--renders` directory receives `full-helper.png` and
`translation-only.png`. Both renders use the same orthographic camera, opaque
emission material and transparent background. The verifier reads each PNG,
measures the centre of its foreground pixels and checks it against the projected
fixture centre under the corresponding source transform, within one pixel.
It also checks that the two silhouettes fit inside the frame and differ.

The native Blender 5.3.0 import emitted no warnings on Windows AMD64.
The CLI reported one missing material library for the synthetic mesh.
The world and relative matrices agreed within `2.23e-16` per coefficient. The
translation-only control had zero position error and a maximum matrix error of `1.0`.

The Blender 5.2.5 LTS consumer replay on Windows AMD64 used native build
`5f2fd03c4701` and the add-on from `9db4a876638a04a5d7b6bd6861f67c7d0897278d`.
The verifier imported the retained, checksummed four-file synthetic package
without warnings. The maximum error per matrix coefficient was
`2.220446049250313e-16` for both world and parent-relative transforms. The
translation-only control preserved the position and had a maximum matrix error
of `1.0`. The consumer receipt SHA-256 is
`638ec97bec090c68cebf7684f3f9bf0bad58fafc7a8e081ef8f405cd1f277b4f`.

A second check generated a fresh four-file package with the sealed Windows AMD64
CLI from `eada15a2e10c24a93e112c49d781726912528a0d`. Blender 5.2.5 LTS build
`5f2fd03c4701` imported it with the add-on from
`0a7162bf7baf35534c63ea54ccf724aa4c5522e5`. Independent composition from the
synthetic archive, DataForge record and model helpers agreed with both evaluated
transforms within `2.220446049250313e-16` per coefficient. The importer emitted
no warnings. The translation-only control preserved position but differed in
orientation by up to `1.0` per coefficient. The producer and consumer receipt
SHA-256 is `8ea48e00079acbffc392df930b426a5911f208552e5b99eff5e7cc583dfc2894`.

A consumer-only replay of that sealed four-file package used importer tree
`8d5c871a1bf5286dd364839a175db0508d5c9225` and Blender 5.2.5 LTS build
`5f2fd03c4701` on Windows AMD64. The mesh imported without warnings. Both
matrix comparisons again agreed within 2.220446049250313e-16 per
coefficient. The translation-only control preserved position and had a
maximum coefficient error of 1.0. The recorded consumer output SHA-256 is
`f23cd2fc4ad148909e53bfcb7b8e0777a874cd454e402a8934bcf550eaa40ffe`.

The controlled 128 × 128 render on Blender 5.2.5 LTS used the same producer
and importer tree. The full-helper silhouette covered 743 pixels and the
translation-only control covered 740. The two masks had no common foreground
pixels. Their centroid errors against the projected source centres were 0.151
and 0.147 pixels respectively. Shifting the predicted centre by six metres
along world X made the verifier fail with a 26.90-pixel error. Blender 5.3.0
build `02f0899d78e3` produced identical alpha pixels for both renders.

The witness covers static placement. The animation-time interpretation remains
unresolved under [ADR-0321](adr/0321-a-ports-ang3-offset-is-degrees-with-x-before-z-and-a-loadout-entry-prefers-its-reference.md).
