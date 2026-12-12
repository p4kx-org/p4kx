# Native macOS support in v0.5.0

This specification extends the [v0.5.0 implementation plan](https://github.com/p4kx-org/p4kx/issues/1115)
and the [release gate](https://github.com/p4kx-org/p4kx/issues/1116). It defines required release
acceptance. Delivery requires the evidence below.

## Supported target

- Ship `p4kx` (CLI), `p4kx-gui` (GUI) and `p4kx-mcp` (stdio) for Apple Silicon,
  `aarch64-apple-darwin`, with macOS 26 Tahoe as the minimum. Declare the deployment target in
  the build and the minimum OS in the app bundle. Verify the actual packaged Mach-O architecture
  and deployment target for every shipped executable and any bundled libraries.
- Exercise the v0.5.0 workflows on the minimum OS and the approved macOS 27 runner.
  P4KX runs as a native ARM64 process. Wine and CrossOver supply optional game installations.
  Standalone Archives and manually selected installations work without either runtime.
- Keep Archive browsing, Comparison, Extraction, conversions, Catalog and Media Exports, and
  read-only MCP operations available through their existing entry points and shared contracts.
  Verify the native Blender 5.2 LTS add-on installation and import of a synthetic P4KX package on
  Apple Silicon. Check the hierarchy, materials, textures and a representative rig and animation
  against fixture expectations.

## Discovery and desktop behavior

- Extend the shared bounded Channel and launcher-source discovery for Wine and CrossOver. Read
  the standard Wine prefix (`~/.wine`), explicit `WINEPREFIX` and P4KX-configured roots, standard
  CrossOver bottle locations and configured CrossOver bottle roots. Document the supported
  settings and precedence. Finder launches must discover standard locations and saved settings.
  Keep manual folder and Archive selection available.
- Reuse the admitted prefix and launcher-log sources for Channels, public patches and the Guard.
  Test default and custom libraries, drive mapping, duplicate/aliased sources, cache invalidation,
  missing sources and partial discovery. Read only the existing permitted launcher sources.
  Retain the protection of discovered and manually selected game installations and Archives.
- Detect a running Star Citizen process under Wine or CrossOver using native macOS process
  evidence and the shared Guard states and warnings. Verify running, stopped and unavailable
  observation cases. A launcher or unrelated Wine process alone is insufficient evidence that
  the game is running. Cover protected paths through aliases, symlinks and different case
  spellings according to the actual volume, including write attempts through existing aliases.
- Verify the macOS profile, data and cache locations, native Metal rendering, and the synthetic
  desktop and audio cases supported by the hosted runner. The
  [optional macOS desktop procedure](macos-desktop-verification.md) covers additional observations
  such as Finder, system clipboard, native dialogs, external volumes and CoreAudio playback.

## DMG, signing and updates

- Publish one ARM64 DMG on GitHub Releases. It contains a relocatable `P4KX.app` with all three
  native programs, resources and notices. Support Finder drag-to-install and launch. Document
  CLI invocation and the executable path for an MCP client. Verify these paths after relocating
  the bundle or launching through a user-owned symlink. Normal use requires neither developer
  tools nor a package manager.
- Use Developer ID Application signing with hardened runtime and Apple notarization when
  available. Validate the signature and stapled ticket on the final DMG in the hosted consumer.
  Record Gatekeeper behavior when the environment can exercise it. If Developer ID or notarization is unavailable, publish an ad-hoc-signed
  DMG, identify that mode and its reason in release evidence, and describe the first-launch
  approval in the Release notes. Report a signing or notarization validation failure as a failure.
  PR package dry runs must work with ad-hoc signatures and without signing secrets.
  `hdiutil create` can retry after exit 1 with the exact final stderr line
  `hdiutil: create failed - Resource busy`. It waits 500 ms before the first
  retry and 1 s before the second, clearing only its unsigned staging file
  before retrying. Successful creation moves the image to the package path
  without overwriting an existing file.
- A standalone build verifies its signed image locally. In the release workflow
  the producer verifies the signature and any stapled ticket and uploads a
  signed candidate. Two fresh runners download that exact artifact. Each runs
  `hdiutil verify`, checks signing, mounts the image read-only and tests the
  relocated applications. The minimum and current macOS receipts must each
  include `verified_image_sha256`. Assembly downloads each named receipt into
  its own directory and rejects artifact digest mismatches. The image digest
  must match before and after
  verification, after copying the mounted bundle, and at release assembly.
  A missing receipt or a different digest blocks the package.
- Signed-image verification retries after waits of 0.5, 1, 2, 4 and 8 seconds for exit 1 with
  the exact final stderr line `hdiutil: verify failed - Resource temporarily unavailable`.
  Each retry samples visible open handles for that image with `lsof`. A sample
  can help diagnose contention. It cannot establish who held a lock earlier.
  A checksum failure, unrelated stderr or exhaustion of the retry schedule
  fails the package.
- Store the bounded distribution identity in `Contents/Resources/p4kx-distribution.json`. All
  three binaries use the shared update selector with their running target and package identity.
  Cover a compatible DMG, a missing or incompatible asset, malformed identity, and Release-page
  fallback. Keep the update check opt-in and link-only.

## Native acceptance and release evidence

- Extend the one platform contract in `.config/platforms.json` and its existing build, cache,
  nextest, runtime and release consumers. Keep the pinned compiler and test runner, add Mach-O
  checks alongside PE/ELF checks, and reject wrong-target, wrong-host or wrong-source artifacts.
  Run the required synthetic test suites, doctests, lints and repository checks on native macOS.
- On each supported verification OS, launch the packaged CLI for synthetic Archive list,
  Extraction and conversion, use MCP initialize, tools/list and a representative read-only
  request, and start, draw and exit the GUI. Verify DMG mounting, copied-bundle execution,
  relocation and profile behavior through the hosted native package consumer.
- Record OS version, CPU, Mach-O identities, exact source commit, tool pins, binary hashes, DMG
  hash and successful check results. The hosted native checks determine macOS release acceptance.
  Record unavailable capabilities and any optional physical observations separately. Required
  native checks need executed results on Apple Silicon. Real Archive evidence stays local or
  explicitly private.
- Final v0.5.0 preflight requires five native targets, thirteen native packages, fifteen
  target/application SBOMs and five target-bound runtime records, including the macOS minimum and
  current OS evidence. Include the DMG in existing checksum, notice, provenance, attestation and
  scan gates for the exact published bytes. The Blender add-on retains its separate asset and
  provenance. Update the supported-platform guide, installation help, Release notes and changelog
  when implementation and evidence are ready.

The Apple Silicon CI job builds and runs the native nextest archive, then runs
formatting, Clippy, repository checks, doctests, schema and concurrency checks, and
generates the native Blender fixture on the same runner. The five native Blender
consumer jobs each verify the fixture artifacts from all five target producers.

Hosted verification mounts and executes the same DMG on the macOS 26 runner and the native
macOS 27 runner selected by the xcode-27 label. One target runtime record binds both
executions to the same DMG and application digests. Each guest starts the relocated GUI with
a fresh `P4KX_FOLDERS_ROOT` and extraction conversion enabled. The
[profile check](../.github/scripts/macos_profile.py) reads the saved TOML after the window closes.
It requires the nondefault choice to survive and the omitted update preference to appear with its
default value. Assembly requires `profile_roundtrip` on both package records. This check covers
the isolated profile. Finder installation and profile retention across an upgrade remain optional
desktop observations.

Both hosted consumers install the exact
add-on ZIP in pinned native Blender 5.2 LTS and pass the synthetic import on tagged releases,
release pull requests and full dry runs. The macOS release record retains the actual host and
Blender versions, Blender distribution and executable digests, add-on artifact identity and
ZIP digest. During assembly, P4KX hashes the add-on ZIP again and checks that both
hosts recorded that digest and the same artifact ID. Tagged release assembly
requires the exact approved macOS 27 runner version
and publishes the same add-on artifact used for the smoke and attestation.

### Hosted package evidence

The [five-target verification record](release-0.5.0-verification.md#native-packages-and-physical-desktop)
includes the macOS 26.7.3 and 27.0.1 results for `c3b62dab4`.

For PR #1117 head `ac572e896` at merge revision
`27da392284eed8c67cf58c15ea473089d6c0a20c`, both hosted Apple Silicon guests
mounted the DMG read-only, ran the relocated bundle and verified the exact release
add-on ZIP in native Blender 5.2.4. The `macos-26` guest reported macOS
26.7.2 (25G332). The `xcode-27` guest reported macOS 27.0.1 (26A434).
Package assembly accepted the paired receipts. The approved hosted baseline for
pull-request verification and tagged releases is macOS 27.0.1. Update the release
pin after GitHub supplies the newer Apple Silicon guest and verifies it with the
same package and add-on checks. The recorded run establishes only the observed OS builds.
[Minimum guest](https://github.com/p4kx-org/p4kx/actions/runs/45530796171/job/138990049485) ·
[Current pull-request guest](https://github.com/p4kx-org/p4kx/actions/runs/45530796171/job/138990049813) ·
[Hosted package assembly](https://github.com/p4kx-org/p4kx/actions/runs/45530796171/job/138990050506)

For PR #1117 head `36181deeb` at merge revision
`eb6c0aceade893baf0639d337427b072131d0114`, both Apple Silicon guests again
executed the mounted DMG and verified the add-on ZIP in native Blender 5.2.4.
The observed versions were macOS 26.7.2 and 27.0.1. Package assembly published
the DMG after verifying both guest receipts.
[Minimum guest](https://github.com/p4kx-org/p4kx/actions/runs/45714089604/job/139574882502) ·
[Current guest](https://github.com/p4kx-org/p4kx/actions/runs/45714089604/job/139574882535) ·
[Assembled package](https://github.com/p4kx-org/p4kx/actions/runs/45714089604/artifacts/15072150981)

At PR #1117 merge `4c31057f8325235e54cb0305792560f78c7262e4`, the minimum and
current hosted Apple Silicon jobs again mounted the DMG read-only, ran the
relocated app and tested the exact release add-on in native Blender 5.2 LTS.
The paired workers completed and the macOS release payload was published as
a workflow artifact for this pull-request candidate.
[Minimum guest](https://github.com/p4kx-org/p4kx/actions/runs/45825321334/job/139954435330) ·
[Current guest](https://github.com/p4kx-org/p4kx/actions/runs/45825321334/job/139954435276) ·
[Assembled payload](https://github.com/p4kx-org/p4kx/actions/runs/45825321334/artifacts/15123008996)

At PR #1117 merge `3b2c90ab301587c58e3b0b3c4b07d23d55901bb6`, both Apple
Silicon guests mounted the DMG read-only, ran the relocated app and tested
the exact add-on in native Blender 5.2 LTS. Package assembly verified both
guest receipts against the same release record and uploaded the macOS
payload.
[Minimum guest](https://github.com/p4kx-org/p4kx/actions/runs/45963862816/job/140407671574) ·
[Current guest](https://github.com/p4kx-org/p4kx/actions/runs/45963862816/job/140407671622) ·
[Assembled payload](https://github.com/p4kx-org/p4kx/actions/runs/45963862816/artifacts/15184537104)

For PR #1117 head `2745c65bd` at merge revision
`b69111430413a2102276a08b251717b2ef27f7e3`, the hosted producer verified
the signed DMG on its first `hdiutil verify` call. The synthetic retry checks
also passed. Both Apple Silicon guests mounted the image read-only, executed
the relocated bundle and verified the exact add-on ZIP in Blender 5.2.4.
The minimum guest ran macOS 26.7.2 (25G332) and the current guest ran macOS
27.0.1 (26A434). Package assembly verified the paired receipts and uploaded
the PR payload at package version `0.4.2`.
[Producer](https://github.com/p4kx-org/p4kx/actions/runs/46364674558/job/141667702830) ·
[Minimum guest](https://github.com/p4kx-org/p4kx/actions/runs/46364674558/job/141686407716) ·
[Current guest](https://github.com/p4kx-org/p4kx/actions/runs/46364674558/job/141686407773) ·
[Assembled payload](https://github.com/p4kx-org/p4kx/actions/runs/46364674558/artifacts/15353993957)

For PR #1117 head `3c07ccd06` at merge revision
`82339ac9e75c3c56f87187a992f44868cd92c871`, the Apple Silicon producer
verified the signed DMG on its first attempt. The current guest ran macOS
27.0.1 (26A434) and passed read-only mounting, relocated execution and the
exact add-on ZIP check with native Blender 5.2.4. Its runtime receipt archive
has SHA-256 `c61a9baada02da7528158d8f5f690ba1b1b8428e3afa9c62a46f19142cbc3e23`.
The minimum role's `macos-26` job received no hosted runner and was cancelled
before any step ran. The paired package assembly was skipped and this
candidate has no minimum-guest runtime receipt.
[Producer](https://github.com/p4kx-org/p4kx/actions/runs/46449576582/job/141956768738) ·
[Current guest](https://github.com/p4kx-org/p4kx/actions/runs/46449576582/job/141998107346) ·
[Current runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46449576582/artifacts/15398902139) ·
[Minimum runner admission](https://github.com/p4kx-org/p4kx/actions/runs/46449576582/job/141998107400)

For PR #1117 head `d35bd1589` at merge revision
`19f1206aa1d09089fd467f9d8c536a834cb1d6cd`, the Apple Silicon producer
verified the signed DMG. Both hosted guests mounted the image read-only,
executed the relocated bundle and verified the exact add-on ZIP with
native Blender 5.2.4. The minimum guest ran macOS 26.7.2 and the current
guest ran macOS 27.0.1. Package assembly verified the paired runtime
receipts and uploaded the PR payload at package version `0.4.2`.
The payload archive SHA-256 is
`7d98922893bb55be41c8ea8f7119f9a05b40a871e264965918837f29c66b8456`.
[Producer](https://github.com/p4kx-org/p4kx/actions/runs/46489459522/job/142098127195) ·
[Minimum guest](https://github.com/p4kx-org/p4kx/actions/runs/46489459522/job/142135216046) ·
[Current guest](https://github.com/p4kx-org/p4kx/actions/runs/46489459522/job/142135216091) ·
[Assembled payload](https://github.com/p4kx-org/p4kx/actions/runs/46489459522/artifacts/15418706126)

Release run 46508754540 verified PR #1117 merge
`fe5332e8e3db5698d5558763af54bd0cfd91618a`. The two native consumers
verified the same ad-hoc-signed DMG and Blender 5.2.4 add-on. Their
runtime receipts bind macOS 26.7.2 (`25G332`) and macOS 27.0.1
(`26A434`) to that DMG. The paired assembly uploaded the PR package
at version `0.4.2` with payload archive SHA-256
`9137c3956774ba13865f6ec3a181a8f9b681780be0afe545cc8fd22b2d01305c`.
[Minimum guest](https://github.com/p4kx-org/p4kx/actions/runs/46508754540/job/142189845484) ·
[Current guest](https://github.com/p4kx-org/p4kx/actions/runs/46508754540/job/142189845712) ·
[Assembled payload](https://github.com/p4kx-org/p4kx/actions/runs/46508754540/artifacts/15425886576)

Release run `46528081267` verified PR #1117 merge `f80e9a92ddd880686eb5921c07f43d4f855db6e0`
from signed head `5f20c3c6f`. The minimum and current Apple Silicon guests
mounted the tested DMG and verified the exact add-on ZIP with native Blender
5.2.4 on macOS 26.7.2 and 27.0.1. Package assembly verified the two runtime
receipts and uploaded the `0.4.2` rehearsal payload with archive SHA-256
`8a539b4b058d8afb773087e4b1b6d289396a64b55ccf92e7e3afe581abfc33f8`.
[Minimum guest](https://github.com/p4kx-org/p4kx/actions/runs/46528081267/job/142261694827) ·
[Current guest](https://github.com/p4kx-org/p4kx/actions/runs/46528081267/job/142261694919) ·
[Assembled payload](https://github.com/p4kx-org/p4kx/actions/runs/46528081267/artifacts/15433817515)

Release run `46543153302` tested the rehearsal merge
`8f3c46e9c93fbfad4e2e2a07575ffa1ff9f02ca7`. The macOS 26.7.2 producer
exited during `hdiutil create` with `Resource busy`. The native consumers
and assembly were skipped, leaving no macOS rehearsal payload for that
revision.
[Producer failure](https://github.com/p4kx-org/p4kx/actions/runs/46543153302/job/142287120685)

Release run `46555175944` tested merge
`4f59691eefbd485fd6b3179b39f4518d1963163c` on macOS 26.7.2. Native
Metal passed, the unsigned image was created on the first attempt, and
the final signed DMG's checksum verified. GitHub's artifact creation
request then failed with `ENOTFOUND` before the producer artifact was
available. Both native consumers were skipped.
[Producer and upload status](https://github.com/p4kx-org/p4kx/actions/runs/46555175944/job/142328591005)

The producer allows one repeat of the upload using the same staged files.
It uses a separate immutable name for the repeat so a lost response from
the first request cannot cause the second upload to overwrite it. Both
native consumers and package assembly select the successful producer
artifact ID and require the artifact digest. An unsuccessful upload
keeps the package gate closed.

Release run 46566489977 verified PR #1117 merge
891044b501f39c4ad9e7f1d048d566c5b1a7656a. The Apple Silicon producer passed
the native Metal check, created the DMG on the first attempt, verified its
checksum and uploaded the package. The minimum macOS 26.7.2 (25G332) and
current macOS 27.0.1 (26A434) guests mounted the same producer DMG and
published their runtime receipts. Assembly verified the receipt pair and
published the macOS rehearsal at package version 0.4.2 with payload
archive SHA-256 c348b4815178a401b927a076ad72a2a5c77375be32de63c3fe8bd76cdf8271ea.
[Producer](https://github.com/p4kx-org/p4kx/actions/runs/46566489977/job/142366900206) ·
[Minimum guest](https://github.com/p4kx-org/p4kx/actions/runs/46566489977/job/142389976622) ·
[Current guest](https://github.com/p4kx-org/p4kx/actions/runs/46566489977/job/142389976714) ·
[Assembled payload](https://github.com/p4kx-org/p4kx/actions/runs/46566489977/artifacts/15452450170)

Release run `46605527714` verified PR #1117 merge
`ee63dd6d1e5cfb4e969ee5c68764d6784cc54b7a` from signed head `8041d2d18`.
Both Apple Silicon guests verified the same DMG and imported the exact add-on
with native Blender 5.2.4. The minimum runner reported macOS 26.7.2 (25G332)
and the approved current runner reported macOS 27.0.1 (26A434). Package
assembly accepted both receipts and published the `0.4.2` rehearsal.
The published archive SHA-256 is
`3760dfb077c7abeb38d9839ddfa75c849b6a91a4822e3b88b7a43848fe69663f`.
[Producer](https://github.com/p4kx-org/p4kx/actions/runs/46605527714/job/142497648771) ·
[Minimum runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46605527714/artifacts/15470436892) ·
[Current runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46605527714/artifacts/15470567008) ·
[Assembled payload](https://github.com/p4kx-org/p4kx/actions/runs/46605527714/artifacts/15470241735)

Release run `46623628285` verified merge
`e885e220fbce164c24904ead35258f28a19c3c93` from signed head `a41a41b61`.
Both Apple Silicon guests verified DMG SHA-256
`ba9bf657323ee1d7a5832d357f78dce9e4ede40804ea709c733fa615d0ee5846` and
the exact add-on with native Blender 5.2.4. Package assembly published the
`0.4.2` rehearsal for the paired macOS 26.7.2 and 27.0.1 results.
[Minimum runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46623628285/artifacts/15480700708) ·
[Current runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46623628285/artifacts/15481445052) ·
[Assembled payload](https://github.com/p4kx-org/p4kx/actions/runs/46623628285/artifacts/15479258899)

Release run `46641033155` verified merge
`0ef8a0fe8233bd2e0af58706e1227691a4f2a644` from signed head `b0e25ae5a`.
The minimum macOS 26.7.2 (25G332) and current macOS 27.0.1 (26A434)
Apple Silicon guests verified DMG SHA-256
`d997801938e6088108a199741b255048d000413838099263cec9c7b72b0f62e8` and the
same installed add-on with native Blender 5.2.4. Assembly published the
paired `0.4.2` rehearsal payload.
[Minimum runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46641033155/artifacts/15488313630) ·
[Current runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46641033155/artifacts/15489102706) ·
[Assembled payload](https://github.com/p4kx-org/p4kx/actions/runs/46641033155/artifacts/15489712602)

Release run `46659099698` verified merge
`fc0bcf02a65d2a3136e5fd274182693cd2ca1fb2` from signed head `0b1af8255`.
The Apple Silicon guests on macOS 26.7.2 (25G332) and 27.0.1 (26A434)
mounted the same read-only DMG with SHA-256
`efa2e8237d35c365bf5d93f390ab874af00ed9f85eee410fc069209cf3dd0dbf`.
Both verified the rehearsal signature, the relocated bundle, the CLI
symlink and native CLI, MCP and GUI execution. Each installed and imported
the exact release add-on with native Blender 5.2.4. The minimum guest
also verified the Metal adapter. Assembly verified the receipt pair
and published the `0.4.2` rehearsal payload with archive SHA-256
`00a85f5e65d6e651c5b1824275563747ed15e66ad13dcbe2360023110d9a04ad`.
[Minimum runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46659099698/artifacts/15500283812) ·
[Current runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46659099698/artifacts/15502031219) ·
[Assembly](https://github.com/p4kx-org/p4kx/actions/runs/46659099698/job/142734046435) ·
[Assembled payload](https://github.com/p4kx-org/p4kx/actions/runs/46659099698/artifacts/15501646902)

Release run `46714272427` tested merge
`5970165589e83d6faabf2bd5f14ed6a1b752af85` from signed head `8427b19d17`.
The producer published the native DMG. The current Apple Silicon guest on
macOS 27.0.1 (26A434) mounted that DMG, verified relocation and native runtime
behavior, and imported the packaged Blender add-on. It published its runtime
receipt.
The `macos-26` job waited for a hosted runner from 19:14:04 to 19:29:05 UTC.
GitHub cancelled it before runner assignment and recorded that no hosted
runner acquired the job. Package assembly skipped this attempt because the
required minimum-runtime receipt was absent.
[Producer artifact](https://github.com/p4kx-org/p4kx/actions/runs/46714272427/artifacts/15528281005) ·
[Current runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46714272427/artifacts/15529726597) ·
[Minimum guest](https://github.com/p4kx-org/p4kx/actions/runs/46714272427/job/142916636361) ·
[Assembly](https://github.com/p4kx-org/p4kx/actions/runs/46714272427/job/142926993227)

Release run `46771034809` exercised merge
`c7a8b1b9b31cba6bfa3bc43c96653c5ec68b2db3` for the `0.4.2` rehearsal.
The Apple Silicon producer drew and read back a native Metal frame. Both
macOS 26.7.2 (25G332) and 27.0.1 (26A434) guests mounted the same DMG
read-only, verified relocation and ran its CLI, MCP and GUI. Both guests
installed and imported the packaged extension with Blender 5.2.4.
The DMG SHA-256 was
`ae55c838d2dbb671201edd8292dcd60138120b8fae354dc546fe4177d45ba505`.
Assembly published the paired package archive with SHA-256
`3caf8b73ea500b25a76d6c044fd830964b4b7589be16a259fc080043dc293a30`.
[Minimum runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46771034809/artifacts/15554108162) ·
[Current runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46771034809/artifacts/15554158727) ·
[Assembled payload](https://github.com/p4kx-org/p4kx/actions/runs/46771034809/artifacts/15556145720)

Release run `46786757136` verified merge
`e4fc9d3c917ed27ade6888167d739b0ffabbd0c5` from signed head `f2620acd5`.
The native Apple Silicon guests on macOS 26.7.2 (25G332) and 27.0.1 (26A434)
executed the same read-only DMG. Both receipts bind the packaged CLI, MCP and
GUI and the native Blender import to DMG SHA-256
`0a23d032b196c4a6ce735d195b1b6722049144f55d89feb9a6fc4067203ba7a2`.
The assembled macOS `0.4.2` rehearsal archive has SHA-256
`ae96673c3b5ffe30f21a008d8a5ca7a184550f9b6ee780a812a436be25ae1642`.
The run retained the macOS package and its receipts. The full release matrix
remained incomplete after the Windows AMD64 MSI job was cancelled.
[Minimum runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46786757136/artifacts/15562946546) ·
[Current runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46786757136/artifacts/15562089776) ·
[Assembled macOS payload](https://github.com/p4kx-org/p4kx/actions/runs/46786757136/artifacts/15562164650)

CI run `46833201108` verified PR #1117 head `4f796c5e7` at merge
`d066e1035ca4e7e5ec2915ac29163350f521269c`. On native macOS 26.7.2 (25G332),
13,011 Nextest tests passed, followed by the required Clippy, doctest, schema,
concurrency and Blender fixture checks. The runtime receipt records successful
CLI and MCP checks, GUI frames, Metal readback and operation without an audio
device. Physical desktop checks remain separate.
[Apple Silicon CI job](https://github.com/p4kx-org/p4kx/actions/runs/46833201108/job/143295445079) ·
[Native runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46833201108/artifacts/15585315085)

Release run `46833201890` used the same merge for the `0.4.2` rehearsal.
Both native guests, macOS 26.7.2 (25G332) and 27.0.1 (26A434), mounted the
same DMG read-only, launched the relocated CLI, MCP server and GUI, checked
the CLI symlink and imported the same add-on with Blender 5.2.4. The producer
passed native Metal readback. The DMG SHA-256 was
`ae20c4bf994d3a036a159bf3c41f6a6d0ec1dc59482be65bdb430b6b3e301723`.
Both receipts verified its ad-hoc signature in `package-dry-run` mode.
The tagged v0.5.0 package requires its own paired runtime and signing evidence.
[Minimum runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46833201890/artifacts/15584679592) ·
[Current runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46833201890/artifacts/15585177007) ·
[Assembled macOS payload](https://github.com/p4kx-org/p4kx/actions/runs/46833201890/artifacts/15585630367)

Release run `46870500137` tested merge `b9a179f1b42c9f64f9ef5f315ca5201cfa1f8337`
from `3919dd871`. The Apple Silicon producer on macOS 26.7.2 (25G332) passed
native Metal and created the unsigned disk image. The final image's `hdiutil verify`
returned `Resource temporarily unavailable` on all three attempts between 12:17:00
and 12:17:03 UTC. Verification stopped before the producer uploaded a DMG. Both native
consumers skipped this attempt.

Release run `47052466579` built the v0.5.0 branch package from merge
`b485647384281cb9ccd7237f5a085741e07bf8b3`, with Rust 1.100.0 and Nextest
0.9.151. All three native ARM64 binaries declare macOS 26.0.0 as their
deployment minimum. macOS 26.7.2 (25G332) and 27.0.1 (26A434) both
mounted the same DMG read-only, launched the relocated CLI, MCP server
and GUI, exercised the CLI symlink, and installed and imported the
packaged add-on in native Blender 5.2.4. The minimum runner also recorded
a successful Metal adapter check.

The DMG SHA-256 was
`6aefbda47e253477a726a397d25454e5da3b75842d2647ca1bb15c87725a32be`.
Both jobs verified the ad-hoc signature in branch package rehearsal mode.
[Minimum runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/47052466579/artifacts/15697595304) ·
[Current runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/47052466579/artifacts/15695943216) ·
[Executed package](https://github.com/p4kx-org/p4kx/actions/runs/47052466579/artifacts/15697423247)

The [three-attempt failure](https://github.com/p4kx-org/p4kx/actions/runs/46870500137/job/143423531139#step:8:1)
also occurred with six attempts in [run 47538934254](https://github.com/p4kx-org/p4kx/actions/runs/47538934254/job/145732749842).
The producer created the image at 16:47:05 UTC. Verification failed through
16:47:21 UTC. The log does not establish which process held the image or
whether its checksum was valid.

The [v0.5.0 branch rehearsal](https://github.com/p4kx-org/p4kx/actions/runs/47699300984)
passed on the first attempt for merge `9b2bee38eda57581f409f7aa3c72f4db8a6628b2`
with Rust 1.100.1 and Nextest 0.9.151. The Apple Silicon runners on
[macOS 26.7.2 (25G332)](https://github.com/p4kx-org/p4kx/actions/runs/47699300984/artifacts/16011270288)
and [macOS 27.0.1 (26A434)](https://github.com/p4kx-org/p4kx/actions/runs/47699300984/artifacts/16010522378)
mounted the same DMG read-only and verified its ad-hoc signature. Both ran
the relocated CLI, MCP server and GUI, exercised the CLI symlink, and installed
and imported the packaged add-on in Blender 5.2.4.

The [rehearsal at `a40a214fb`](https://github.com/p4kx-org/p4kx/actions/runs/47901478606)
passed on attempt 3. The [minimum guest](https://github.com/p4kx-org/p4kx/actions/runs/47901478606/job/146973548997)
ran macOS 26.7.2 (25G332) after the first two attempts ended before it started.
The minimum and current Apple Silicon guests verified the same ad-hoc-signed DMG,
relocated CLI, MCP server and GUI, and native Blender 5.2.4 add-on import.

Verify the tagged image on both hosts and record its SHA-256 and actual signing mode.

## References

- [Shared native platform contract (ADR-0343)](adr/0343-one-native-platform-contract-and-target-bound-runtime-evidence.md)
- [Read-only installations (ADR-0036)](adr/0036-read-only-towards-the-installation.md)
- [Launcher discovery and protection](channel-discovery.md)
- [Rust macOS targets](https://doc.rust-lang.org/rustc/platform-support/apple-darwin.html)
- [GitHub native runner images](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)
- [Apple bundle layout](https://developer.apple.com/documentation/bundleresources/placing-content-in-a-bundle)
- [Apple distribution and notarization](https://developer.apple.com/documentation/xcode/packaging-mac-software-for-distribution)
- [Apple Gatekeeper first-launch behavior](https://support.apple.com/en-us/102445)
- [CrossOver bottle directories](https://support.codeweavers.com/en_US/change-the-bottle-directory-in-crossover-mac)
