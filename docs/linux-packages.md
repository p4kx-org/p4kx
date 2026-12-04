# Linux packages and native verification

The v0.5.0 release contract includes AMD64 and ARM64 versions of the GUI, CLI and MCP server
in tar.gz, AppImage, deb and Flatpak distributions. Target rows and asset suffixes come from
[the platform contract](../.config/platforms.json); [Linux package settings](../.config/linux-packaging.json)
define the application identity, baseline and sandbox capabilities.

The minimum host baseline for tar.gz, AppImage and deb is **Ubuntu 24.04 / glibc 2.39**.
Flatpak uses **Freedesktop Platform 25.08**, with its separate runtime ABI, and additionally
requires **host Documents-portal API 5 or later with `GetHostPaths`**. A host can meet the native
Ubuntu/glibc baseline while still lacking this separate Flatpak prerequisite. These are release
requirements. Native results are established by the source-bound runtime artifacts of the
corresponding GitHub run, rather than by a successful local Windows build.

## Linux-Hilfe auf Deutsch

### Paket wählen

Prüfe die CPU mit `uname -m`. Wähle für `x86_64` (AMD64, Debian `amd64`) das Ziel
`x86_64-unknown-linux-gnu` und für `aarch64` (ARM64, Debian `arm64`) das Ziel
`aarch64-unknown-linux-gnu`. Der Release-Vertrag sieht auf beiden CPUs GUI, CLI und MCP
als tar.gz, AppImage, deb und Flatpak vor. Die Installation und die Aufrufe für alle drei
Programme stehen in der gemeinsamen Tabelle. [Installieren und starten](#install-and-start)

Die Basis für tar.gz, AppImage und deb ist Ubuntu 24.04 mit glibc 2.39. Flatpak nutzt
Freedesktop Platform 25.08 und benötigt auf dem Host ein Documents-Portal ab API 5
mit funktionierender, authentifizierter Hostpfadabfrage. P4KX kann ein vorhandenes `Data.p4k`
auf beiden CPUs mit dem jeweils nativen Paket öffnen. Für Star Citizen und Wine gelten
deren eigene Plattformanforderungen.

### Archiv und Wine-Präfix auswählen

Wähle **Archiv hinzufügen …** für eine `Data.p4k` oder **Ordner hinzufügen …** für den
Kanalordner mit der `Data.p4k` oder für die Star-Citizen-Bibliothek. Nutze den
tatsächlichen Linux-Dateipfad, etwa unter `drive_c` im Wine-Präfix.

Für ein eigenes Präfix setze `WINEPREFIX` vor dem Start auf dessen absoluten Pfad
oder ergänze den Pfad im aktiven Profil:

```toml
[wine]
prefixes = ["/pfad/zum/StarCitizen-Praefix"]
crossover_bottle_roots = ["/pfad/zu/CrossOver/Bottles"]
```

`prefixes` nennt einzelne Präfixe. `crossover_bottle_roots` nennt Ordner, deren direkte
Unterordner die CrossOver-Flaschen sind. Beide Einstellungen verwenden absolute Pfade.

Die Suche beginnt mit `WINEPREFIX` und den konfigurierten Präfixen in ihrer Reihenfolge.
Danach prüft P4KX `~/Games/star-citizen` und `STEAM_COMPAT_DATA_PATH/pfx`. Konfigurierte
Steam-Installationen haben Vorrang vor den Standardpfaden `$XDG_DATA_HOME/Steam`,
`~/.steam/steam`, `~/.steam/root`, `~/.local/share/Steam` und den Steam-Pfaden
`data/Steam` und `.local/share/Steam` im Flatpak-Profil `~/.var/app/com.valvesoftware.Steam/`.
P4KX liest `steamapps/libraryfolders.vdf` und `config/libraryfolders.vdf` in dieser
Reihenfolge und prüft anschließend ausdrücklich konfigurierte Bibliotheken. In jedem
Bibliothekspfad liegen die Proton-Präfixe unter `steamapps/compatdata/<numerische App-ID>/pfx`.

Auf konfigurierte Bottles-Wurzeln folgt `$XDG_DATA_HOME/bottles/bottles` (Standard
`~/.local/share/bottles/bottles`). P4KX prüft danach konfigurierte CrossOver-Wurzeln
und den Flatpak-Pfad `~/.var/app/com.usebottles.bottles/data/bottles/bottles`. Für Lutris oder eigene
Installationen prüft P4KX anschließend direkte Unterordner von `~/Games`. P4KX prüft die
exakte Schreibweise jedes Pfadbestandteils zuerst und akzeptiert andernfalls nur einen
eindeutigen Treffer ohne Beachtung der ASCII-Groß- und Kleinschreibung. Eine mehrdeutige
oder unvollständige Suche wird gemeldet.
Unter Flatpak kann die Suche nur Präfixe sehen, die in der Sandbox lesbar sind.
Wähle bei mehreren Installationen mit `--user --arch=x86_64` oder
`--user --arch=aarch64` die passende native Variante.
[Suchpfade und Prioritäten](channel-discovery.md#inputs-and-priority) · [Flatpak-Freigaben](#profiles-audio-and-sandbox-access)

### Profil und Flatpak-Dateizugriff

| Inhalt | XDG-Pfad bei nativen Paketen | Standard |
| --- | --- | --- |
| Einstellungen und gespeicherter Archivschlüssel | `$XDG_CONFIG_HOME/P4KX` | `~/.config/P4KX` |
| Cache | `$XDG_CACHE_HOME/P4KX` | `~/.cache/P4KX` |
| Anwendungsdaten | `$XDG_DATA_HOME/P4KX` | `~/.local/share/P4KX` |

Ist eine XDG-Variable leer, ungesetzt oder relativ, gilt der Standardpfad. Einstellungen
stehen in `settings.toml`, der gespeicherte Schlüssel in `archive.key`. Unter Flatpak
liegen diese Dateien in `~/.var/app/io.github.p4kx_org.p4kx/config/P4KX`. Cache und
Anwendungsdaten liegen im selben Flatpak-Profil unter `cache/P4KX` und `data/P4KX`.
[Profilordner und expliziter Profilpfad](profile-folders.md)

P4KX öffnet das Spielarchiv lesend. Flatpak hat Lesezugriff auf `~/Games/star-citizen`.
Für andere Präfixe kannst du den konkreten Pfad mit `:ro` freigeben. Alternativ
erteilst du in der Dateiauswahl eine Lesefreigabe für das Archiv. Wähle den separaten
Exportordner mit Lese- und Schreibzugriff. Dateiexporte verwenden diesen Ordner auch
für temporäre Dateien. Die Installation bleibt durch die Prüfung der Hostpfade
geschützt. Die beiden Befehle unter [Flatpak-Freigaben](#profiles-audio-and-sandbox-access)
zeigen den getrennten Lesezugriff für das Archiv und den Schreibzugriff auf einen
vorhandenen Ausgabeordner. Für CLI und MCP verwendest du die von Flatpak ausgegebenen
Portalpfade.

Die Paketprüfung protokolliert CLI, MCP und GUI je CPU und zeichnet Frames mit Xvfb
und lavapipe. Die native CI prüft zusätzlich X11- und HiDPI-Wayland-Frames. Auf beiden
Linux-CPUs stehen physische Prüfungen für Hardware-GPU, hörbare Wiedergabe,
Dateidialoge, Zwischenablage, Drag-and-drop, den interaktiven 3D-Viewer sowie das
Erscheinungsbild von Theme und Lato-Schrift aus. Zur Release-Abnahme gehört der
physische Nachweis auf dem Windows-AMD64-Desktop des Maintainers.
[Native Prüfungen](#required-native-checks)

## Install and start

Use `uname -m` to check the Linux host CPU. Select `x86_64-unknown-linux-gnu` for
`x86_64` (AMD64 or Debian `amd64`) and `aarch64-unknown-linux-gnu` for `aarch64`
(ARM64 or Debian `arm64`). Every package name starts with `P4KX-<version>-<target>`.
P4KX can open an existing `Data.p4k` natively on either CPU. Star Citizen and Wine have
their own platform requirements.

| Suffix | Contents and start command |
| --- | --- |
| `.tar.gz` | Extract with `tar -xzf ./P4KX-<version>-<target>.tar.gz`. Open the extracted `P4KX-<version>-<target>` directory and run `./bin/p4kx-gui`, `./bin/p4kx` or `./bin/p4kx-mcp`. |
| `.AppImage` | Run `chmod +x ./P4KX-<version>-<target>.AppImage`, then `./P4KX-<version>-<target>.AppImage` for the GUI. Put `--cli` or `--mcp` before the application's arguments to start the CLI or MCP server. |
| `.deb` | Install with `sudo apt install ./P4KX-<version>-<target>.deb`; run `p4kx-gui`, `p4kx` or `p4kx-mcp`. |
| `.flatpak` | Install with `flatpak install --user --bundle ./P4KX-<version>-<target>.flatpak`; run `flatpak run --user --arch="$(uname -m)" io.github.p4kx_org.p4kx`. |

Direct AppImage launch needs a FUSE device accessible to the current user and a compatible
mount helper on `PATH`. On Ubuntu 24.04, the `fuse3` package supplies `fusermount3`.
The runtime already includes libfuse3. If FUSE is unavailable, use
`./P4KX-<version>-<target>.AppImage --appimage-extract-and-run`. Add `--cli` or `--mcp`
after that runtime option.

The AppImage retains linuxdeploy's relative root desktop and icon links and adds the matching
`.DirIcon` link. Packaging checks their installed targets and original bytes, preserves the exact
three-command `AppRun`, and tests link resolution and dispatch after relocating a synthetic AppDir.

The tar.gz GUI uses the host's window and graphics libraries, the desktop file chooser portal,
and ALSA (`libasound2t64` on Ubuntu 24.04). The deb declares its shared-library and portal
dependencies so `apt` can install them. [Ubuntu runner dependencies](../.github/scripts/install-linux-package-dependencies.ps1)

The Flatpak bundle gets Freedesktop Platform 25.08 from Flathub. It points to the
[repository descriptor](../packaging/linux/flathub.flatpakrepo) at the exact P4KX source
commit. Normal bundle installation reads this small file automatically.

If that commit is unavailable, for example for an unpublished local build, use a trusted
P4KX source checkout. Run the first command from its root only if your user installation
lacks a verified Flathub remote. Keep existing remote names and filters. Substitute your
remote name in the second command if needed.

```text
flatpak remote-add --user flathub ./packaging/linux/flathub.flatpakrepo
flatpak install --user --arch="$(uname -m)" flathub org.freedesktop.Platform//25.08
```

After that runtime and its extensions install successfully, the manual fallback is
`flatpak install --user --no-deps --bundle ./P4KX-<version>-<target>.flatpak`.
This skips the descriptor download even on Flatpak versions that fetch it for an
already installed runtime. Keep GPG verification enabled.

Flatpak CLI and MCP commands are selected before the application ID:

```text
flatpak run --user --arch="$(uname -m)" --command=p4kx io.github.p4kx_org.p4kx --help
flatpak run --user --arch="$(uname -m)" --command=p4kx-mcp io.github.p4kx_org.p4kx --archive /path/visible/in/sandbox/Data.p4k
```

The deb installs real executables and `p4kx-distribution.json` in `/usr/lib/p4kx`.
The commands under `/usr/bin` link to those executables. The app launcher lives at
`/usr/share/applications/io.github.p4kx_org.p4kx.desktop`, icons under `/usr/share/icons/hicolor`,
and legal notices under `/usr/share/doc/p4kx`. Use `man p4kx`, `man p4kx-gui` or `man p4kx-mcp`
for the installed manual pages. The deb declares the native architecture and combines
shared-library dependencies with the window, audio and portal dependencies.
Dependency analysis uses the three absolute staged executable paths and the staged Debian control directory.
The Debian version adds packaging revision `-1` and maps an upstream prerelease separator to
`~`, retaining Debian's prerelease ordering.
`lintian` warnings and errors fail packaging.
The package-local rule for `initial-upload-closes-no-bugs` follows the
[tag's documented non-Debian-archive exception](https://udd.debian.org/lintian-tag.cgi?tag=initial-upload-closes-no-bugs):
these upstream releases have no Debian ITP bug. It applies only to that package/changelog context.
Native synthetic-package checks require that this rule is active and unrelated errors still fail.

The Linux window, desktop file, icons and Flatpak use the same reverse-DNS identity
`io.github.p4kx_org.p4kx`. The existing theme, typefaces and rendering behavior are retained.

## Find an Archive

In the GUI, use **Add Archive…** to register a `Data.p4k`, or **Add folder…** to register the
Channel folder containing it or the Star Citizen library. Use the Linux host path, such as a path
below `drive_c` in a Wine prefix. A manual entry remains available if automatic discovery cannot
identify the installation. For the native CLI, use `p4kx channels add` with that same host path.

```sh
p4kx channels add '/absolute/path/to/prefix/drive_c/Games/StarCitizen/LIVE/Data.p4k'
p4kx channels
```

For tar.gz, substitute `bin/p4kx` from the extracted package. For AppImage, pass `--cli`
before `channels`. For Flatpak, use `flatpak run --command=p4kx io.github.p4kx_org.p4kx`
with a path visible in the sandbox. [Flatpak file grants](#profiles-audio-and-sandbox-access)

For a custom Wine prefix, set `WINEPREFIX` to its absolute path before starting P4KX, or add
it to the active profile's `settings.toml`.

```toml
[wine]
prefixes = ["/absolute/path/to/prefix"]
crossover_bottle_roots = ["/absolute/path/to/CrossOver/Bottles"]
```

`prefixes` names individual prefixes. `crossover_bottle_roots` names parent folders
whose immediate children are CrossOver bottles. Both settings take absolute paths.

P4KX checks `WINEPREFIX` and configured prefixes first, followed by `~/Games/star-citizen`
and `STEAM_COMPAT_DATA_PATH/pfx`. It checks configured Steam installations before the
standard Steam roots. Steam libraries from `steamapps/libraryfolders.vdf` and
`config/libraryfolders.vdf` are checked before explicitly configured libraries. P4KX then
checks configured Bottles roots, the standard native Bottles root, configured CrossOver
roots and the Flatpak Bottles root.
P4KX then checks immediate `~/Games` children for Lutris or custom installs. Each component
uses an exact spelling first, then a unique ASCII case-insensitive match. Ambiguous or
incomplete discovery is reported.
Flatpak discovery can only read prefixes visible inside the sandbox. For a user-installed
bundle, select a specific architecture with `--user --arch=x86_64` or
`--user --arch=aarch64` before the application ID.
[Search roots and priority](channel-discovery.md#inputs-and-priority), [Profile folders](profile-folders.md), [Flatpak file grants](#profiles-audio-and-sandbox-access)

## Upgrade and remove installed packages

For a new deb, run `sudo apt install ./P4KX-<version>-<target>.deb` over the existing
`p4kx` package for the same CPU. Remove it with `sudo apt remove p4kx`.

For a newer Flatpak bundle, run `flatpak install --user --bundle ./P4KX-<version>-<target>.flatpak`.
The bundle replaces the deployed commit of the existing stable app ref for that CPU. Remove
the native app with `flatpak uninstall --user --arch="$(uname -m)" io.github.p4kx_org.p4kx`.
These removal commands preserve profile data.

For tar.gz and AppImage, launch the newly extracted directory or new image directly.

## Profiles, audio and sandbox access

Native packages use the usual XDG profile folders; Flatpak uses its per-application profile.
Packages own neither settings nor the stored Archive key. Removing deb or Flatpak without an
explicit data-deletion request preserves profile data. Smoke processes use the actual
[`P4KX_FOLDERS_ROOT` resolver](profile-folders.md), and preservation sentinels contain synthetic
text rather than a real key.

The Flatpak grants Wayland, fallback X11, direct-rendering devices, IPC, PulseAudio and network
access for the opt-in anonymous update check. It has read-only access to
`~/Games/star-citizen`. It requests neither unrestricted home/host access nor host process
execution. For another Wine prefix, add a read-only grant for the precise location:

```text
flatpak override --user --filesystem=/absolute/custom/prefix:ro io.github.p4kx_org.p4kx
```

File chooser selections use Documents-portal grants: Archive input requires read access;
export destinations require read/write access. Atomic file exports also need access to the
selected parent directory for sibling temporary files. CLI callers can grant the input Archive
and an existing, separate output directory with distinct permissions.

```sh
flatpak document-export --unique --transient --app=io.github.p4kx_org.p4kx \
  --allow-read --forbid-write '/absolute/path/to/Data.p4k'
flatpak document-export --unique --transient --app=io.github.p4kx_org.p4kx \
  --allow-read --allow-write '/absolute/path/to/export-directory'
```

Pass the returned portal paths to P4KX.
The installation write guard still applies to granted destinations. A file-only Archive grant
can hide its host parent and `Bin64`; authenticated origin lookup alone does not prove that the
source is an ordinary copy. If installation membership or existing-target identity cannot be
established, the write is refused with an uncertainty explanation. A separate write grant does
not override source protection.

The Flatpak window asks for a parent folder and one file or package-folder name for these
exports. The system chooser selects the parent; the displayed full path is the actual output.
For a Blender package, its name creates a child of that selected parent. Selecting a folder
does not bypass the installation or source checks.

All three Flatpak applications check the Documents prerequisite before opening a profile,
loading a stored key or starting normal work. CLI/MCP startup failure uses exit 1 and the
`[p4kx.runtime.documents-api5]` diagnostic; the GUI shows a prerequisite notice. `--help` and
`--version` remain available. API 4 does not provide an operational mode. The release packages
do not bundle or install a replacement host Documents service.

The sandbox process namespace does not establish whether a host game is running. An observed
positive game-process match is conclusive; a negative sandbox scan produces the existing unknown
status and warning. It never starts a host process to obtain a broader view.

Audio previews use ALSA. A native desktop needs a configured default ALSA device or the
PipeWire/PulseAudio ALSA bridge. Flatpak uses its runtime and PulseAudio socket. Hosted Linux
checks cover software-rendered frames and synthetic file grants on both CPUs. Physical Linux
checks remain open for audible playback, interactive file choosers, clipboard use, drag and
drop, the interactive 3D viewer, theme and Lato appearance, and hardware GPU behaviour.
Release acceptance requires physical desktop evidence on the maintainer's Windows AMD64 desktop.
[Desktop audio verification](supported-platforms.md#desktop-audio-verification)

## Source, licensing and package identity

The P4KX Flatpak descriptor contains the [Flathub repository address](https://dl.flathub.org/repo/config)
and the [public Flathub signing key](https://dl.flathub.org/repo/flathub.gpg) in the
[Flatpak repository format](https://docs.flatpak.org/en/latest/hosting-a-repository.html).
Flathub signs the runtime and SDK. Its primary fingerprint is
`6E5C05D979C76DAF93C081354184DD4D907A7CAE`. The included certificate expires on
14 June 2027. Before expiry or rotation, verify the replacement fingerprint and a current
signed repository index. Update the descriptor, the key digest and fingerprint in the
[Linux package settings](../.config/linux-packaging.json), and this notice together.
Recheck both native targets. Older bundles retain their original descriptor URL. If their
key expires, use the manual installation above with a current verified Flathub remote.

Hosted builds compare the published descriptor byte for byte by SHA-256 with the file in
the checked-out commit. Producers and consumers check the configured repository URL,
signature verification for commits and summaries, and the primary key. On each native
target the upgrade fixture starts in an empty user installation. Its bundle must add
Flathub and resolve the exact runtime commit used by the producer. A different commit
fails the check. If Flathub updated the runtime between jobs, rebuild both stages together.

Each distribution includes `p4kx-distribution.json` beside the real executables. The update
selector checks the compiled target and format before choosing a compatible download.

AppImage bundles the GUI's required native shared libraries. Their installed Ubuntu binary and
source versions, ELF machines, hashes and original copyright notices are inventoried. The
embedded static runtime is built natively from the exact type2-runtime source commit, pinned
libfuse/squashfuse sources and hash-checked signed Alpine packages, including compiler runtime
archives. A native linker map rejects archives outside this recorded source closure.
Both native Linux jobs give their initial dependency step 15 minutes. The
[Ubuntu installer](../.github/scripts/install-ubuntu-ci-packages.ps1) selects
the runner's `ubuntu.sources`. The build installs ALSA headers with the package
dependencies in a single refresh. Each stanza must list `deb` and may also list
`deb-src`. The build enables `deb-src` there and keeps the
runner's mirror, architecture, suites and signing key. Verification leaves that
file unchanged. Each refresh requires every requested index to succeed. After a
failure the helper waits 15 seconds before the second attempt and 30 seconds
before the third. Only a successful refresh starts the single install command.
APT reports both phases directly in the job log. Check the phase, attempt,
repository and first APT error when diagnosing an exit. A missing completion
line alone cannot distinguish a stalled process from interrupted reporting.

Ubuntu shared-library sources use the installed source package and version. APT allows two
retries per file and uses 30-second HTTP and HTTPS acquisition timeouts for these downloads.
A terminal acquisition error stops the package build before the source inventory is published.

Each target additionally releases
`P4KX-<version>-<target>-appimage-corresponding-source.tar.gz`. It contains original library
sources and notices, distribution recipes and patches, exact APK inputs, runtime build files
and [relink instructions](../packaging/linux/runtime/RELINK.md). AppImage transformation does
not change the applications' `.text` hashes. Package-specific ELF hashes still change when
RPATH, stripping or packaging changes their surrounding bytes.

The three target-specific application SBOMs include the bundled library/runtime and source
artifact identities. Package, producer metadata, SBOM, source artifact and runtime evidence are
included in release checksums and provenance. Release preflight requires all eight Linux
packages. [Five-target release preflight](supported-platforms.md#release-preflight-and-evidence)

## Required native checks

Contract fixtures, packaging stages, tools and runtime logs use a fresh `RUNNER_TEMP` task keyed
by run, attempt, target and producer/consumer role, outside the cached Cargo build directory.
Consumers require the complete producer matrix to succeed; missing artifacts still fail verification.

Build dependencies explicitly include Ubuntu's `librsvg2-common` GdkPixbuf SVG loader. Before
compiling applications, native checks compose the shipped desktop assets, compose an SVG-only
copy and require a corrupt SVG to fail with a detailed filename/decoder report. This verifies
AppStream image decoding independently of optional packages preinstalled on the runner image.

Flatpak stores the declared `fallback-x11` socket together with its implied `x11` marker. The
effective-metadata check requires both markers and still rejects unrestricted X11 without
`fallback-x11`, extra sockets, filesystem access or bus permissions. The installed metadata is
retained in the native consumer logs before validation.

Documents-portal checks inspect the kernel mount table with `findmnt`: each granted path must
belong to the single `fuse.portal` mount with source `portal`. The authenticated
`GetMountPoint` route may reach its visible sandbox target through a runtime `doc` symlink.
Generic FUSE filesystem labels from `stat` do not establish portal identity. The native logs
retain the actual mount metadata and Flatpak/findmnt versions before testing portal operations.
They separately measure the sandbox runtime directory, canonical document path and mount
inventory; the host runtime-directory spelling does not substitute for those observations.
They also record the measured Documents API version, XML introspection and installed portal
package versions through a bounded probe. The [portal identity core](portal-alias-core.md)
documents the separate host-mapping and write-policy contracts. Native validation uses two
isolated sessions: the stock API-4 session must reject normal Flatpak startup while preserving
help/version, and a source-pinned API-5 session must pass the original packaged runtime checks
and actual grants. Package-smoke launchers bind their temporary writable permission to each
session's actual output directory so the host can hash the extracted bytes. The additional
service binaries are disposable CI inputs, not package
payloads. Compilation, synthetic evidence tests and a recorded interface number do not by
themselves establish real FUSE or package acceptance.

[`release-linux.yml`](../.github/workflows/release-linux.yml) builds on the matching Ubuntu 24.04
native CPU and verifies packages on a fresh matching runner. The consumer validates the source
SHA, pinned compiler/nextest, baseline, CPU and package hashes before execution. Its runtime
record retains `ID`, `VERSION_ID` and `VERSION` from `/etc/os-release`, the native kernel release
and the glibc version. It includes the runner image OS and version when provided. Release
preflight requires the Ubuntu 24.04 and glibc 2.39 observations and a native kernel release.
The consumer exercises each format on the host.

- Real tar executables, the AppImage runtime and AppRun dispatch, installed deb commands and
  installed `flatpak run` commands for all three applications. The AppImage checks require
  both direct FUSE launch and explicit extract-and-run.
- CLI version/help, synthetic Archive listing, byte-exact extraction and CryXml conversion;
  MCP help, initialization, tool listing and an exact Unicode read response.
- Three actual GUI frames under Xvfb with software graphics, followed by normal exit.
- Flatpak application and runtime OSTree identity, effective permission metadata, actual FUSE
  Documents-portal read-only input/write-output grants and installation-alias write refusal.
- In-place upgrades from an older native deb package version and a distinct Flatpak commit
  under the same application ref, with exact replacement metadata and executable bytes,
  candidate launch, uninstall and profile-sentinel preservation. Clean install and launch
  checks run separately. The predecessor packages are workflow-only fixtures built with
  the same native executables as the release candidate and an earlier package version.
  v0.5.0 introduces these Linux release formats.

The synthetic Archive comes from `p4kx-testkit`'s `native_fixture` example. No game data or real
Archive key enters the jobs. An unavailable required capability fails the package job; no skipped
operation is written as a successful runtime proof. Portal-origin behavior remains subject to
the actual FUSE-grant check, and the release job produces no passing proof if it exposes an
installation-alias bypass.

The native Ubuntu CI jobs for PR #1117 head `405e97268` checked merge revision
`5d3d917f424657990fd775b8fae8ac843a3fd528`. All native AMD64 and ARM64 test
shards, doctests and schema checks passed.
[CI run](https://github.com/p4kx-org/p4kx/actions/runs/45315878072)

The branch package run built version `0.4.2` from the same merge revision.
Native AMD64 and ARM64 package consumers passed the four-format application checks,
software-rendered desktop frames, Documents grants and package lifecycle checks. These
AppImage receipts cover extract-and-run.
[AMD64 package job](https://github.com/p4kx-org/p4kx/actions/runs/45315878218/job/138196477374) ·
[ARM64 package job](https://github.com/p4kx-org/p4kx/actions/runs/45315878218/job/138196477207)

Release merge `23addc5e164f65a28a6f258302b30453b331edce` for PR #1117 head
`54121ab3e` passed all four native package checks on AMD64 and ARM64. Both
`executed-packages.json` receipts bind the package to that revision and record
successful AppImage direct FUSE launch and extract-and-run. The same jobs
verified the Flatpak Documents grants and the deb and Flatpak lifecycle.
[AMD64 package job](https://github.com/p4kx-org/p4kx/actions/runs/45359023253/job/138344687384) ·
[ARM64 package job](https://github.com/p4kx-org/p4kx/actions/runs/45359023253/job/138344687148)

Release merge `27da392284eed8c67cf58c15ea473089d6c0a20c` for PR #1117 head
`ac572e896` passed the native package checks on AMD64 and ARM64. Each job
executed the four package launchers with the matching native test archive and
passed the software desktop frames and Documents portal grants.
[AMD64 package job](https://github.com/p4kx-org/p4kx/actions/runs/45530796171/job/138990050234) ·
[ARM64 package job](https://github.com/p4kx-org/p4kx/actions/runs/45530796171/job/138990050604)

At PR #1117 merge `4d334e716cbc87e27525e8e095410a19103c51f5`,
both native CPUs validated their target-bound test archive and ran the
same two per-process Nextest partitions with Rust 1.100.0 and Nextest
0.9.151. Each CPU passed 6,317 tests on the first partition, 6,273 on
the second and the additional X11 and 2× Wayland software GUI checks.
The partitions use synthetic fixtures and run separately from the
native package consumers.
[AMD64 CI](https://github.com/p4kx-org/p4kx/actions/runs/45576709391/job/139081257150) ·
[ARM64 CI](https://github.com/p4kx-org/p4kx/actions/runs/45576709391/job/139081717988)

At that same merge, both package consumers wrote the selected file
through the writable Flatpak Documents grant. They rejected its
origin receipt during host identity validation. The replacement
implementations validate their retained file descriptor before placing
the receipt. That run left receipt publication through Documents grants unverified.
[AMD64 package evidence](https://github.com/p4kx-org/p4kx/actions/runs/45576709479/job/139096347560) ·
[ARM64 package evidence](https://github.com/p4kx-org/p4kx/actions/runs/45576709479/job/139096347666)

Release run `45595367669` completed the Linux AMD64 producer. The ARM64
producer stopped while building the static AppImage runtime because the pinned
Alpine Zstandard package URL returned HTTP 404. The native package consumers
on both CPUs require the complete producer matrix and were skipped.
[AMD64 producer](https://github.com/p4kx-org/p4kx/actions/runs/45595367669/artifacts/15015038853) ·
[ARM64 producer](https://github.com/p4kx-org/p4kx/actions/runs/45595367669/job/139140250867) ·
[Native execution](https://github.com/p4kx-org/p4kx/actions/runs/45595367669/job/139160223476)

At PR #1117 merge `7b08ee65fea2e0bd08ea8e244f2bbc14c17f5d7e` for signed
head `a4723c395`, both native Linux package consumers passed. They exercised
direct AppImage FUSE launch and explicit extract-and-run on AMD64 and ARM64.
Each installed Flatpak used real API 5 Documents grants, published extracted
bytes with their origin receipt, and rejected a competing publication lease.
After lease release, the next export succeeded. The stock API 4 session
recorded the expected prerequisite refusal. The PR package version was `0.4.2`.
[AMD64 package job](https://github.com/p4kx-org/p4kx/actions/runs/45611267510/job/139216272963) ·
[ARM64 package job](https://github.com/p4kx-org/p4kx/actions/runs/45611267510/job/139216273107)

Release merge `eb6c0aceade893baf0639d337427b072131d0114` for PR #1117 head
`36181deeb` passed native execution on both Linux CPUs. The jobs exercised
the tar.gz, AppImage, deb and Flatpak launchers, software-rendered desktop frames
and Documents portal grants. Both published their executed release payloads.
[AMD64 package job](https://github.com/p4kx-org/p4kx/actions/runs/45714089604/job/139569392888) ·
[ARM64 package job](https://github.com/p4kx-org/p4kx/actions/runs/45714089604/job/139569392909)

Release merge `76849e9e755c2b2c1a64a2df8a33f7cbc5219794` for PR #1117 head
`a839b2adad` passed the native Linux package jobs on both CPUs. The required execution
step ran all four packaged launchers, rendered software desktop frames and exercised
Documents portal grants. The jobs uploaded the executed package evidence.
[AMD64 package job](https://github.com/p4kx-org/p4kx/actions/runs/45747658169/job/139680058941) ·
[ARM64 package job](https://github.com/p4kx-org/p4kx/actions/runs/45747658169/job/139680058878)

At PR #1117 merge `4c31057f8325235e54cb0305792560f78c7262e4`, both native Linux
consumer jobs passed the package-launcher, desktop-frame and Documents-grant
execution step. The completed jobs published their source-bound payload
artifacts for their respective CPUs.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/45825321334/job/139945393333) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/45825321334/job/139945393329) ·
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/45825321334/artifacts/15122711905) ·
[ARM64 payload](https://github.com/p4kx-org/p4kx/actions/runs/45825321334/artifacts/15121443860)

At PR #1117 merge `2b4434893ea7092853f24eaf04950e8c3fedb9c8`, the AMD64 and ARM64
consumers validated their target-bound archives and ran all four packaged launchers,
desktop frames and Documents portal grants. Each consumer published the executed
payload for its target.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/45843748173/job/140012583781) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/45843748173/job/140012583827) ·
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/45843748173/artifacts/15132867497) ·
[ARM64 payload](https://github.com/p4kx-org/p4kx/actions/runs/45843748173/artifacts/15133381584)

At PR #1117 merge `3b2c90ab301587c58e3b0b3c4b07d23d55901bb6`, both native
Linux execution jobs ran all four package launchers, software-rendered
desktop frames and Documents-portal grants. The AMD64 and ARM64 jobs each
uploaded their executed release payload.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/45963862816/job/140402095755) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/45963862816/job/140402095744) ·
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/45963862816/artifacts/15182984939) ·
[ARM64 payload](https://github.com/p4kx-org/p4kx/actions/runs/45963862816/artifacts/15183144885)

Both native consumers also passed the package-launcher, desktop-frame and Documents-portal
checks on PR #1117 head `db093cc92`, tested merge `ba3805738b40bb9e9a63ee08aea2793004ea25ab`.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/45978787079/job/140453837510) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/45978787079/job/140453837496) ·
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/45978787079/artifacts/15191180695) ·
[ARM64 payload](https://github.com/p4kx-org/p4kx/actions/runs/45978787079/artifacts/15191375348)

On PR head `8a58c8d2f` and tested merge `127366f76ca889b4d90b380a613d37a90c872cd5`,
both native package jobs again executed all four formats, including GUI and Documents-portal
checks. The Linux checks completed even though the overall Release run was cancelled.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/45993359530/job/140499787753) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/45993359530/job/140499787841) ·
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/45993359530/artifacts/15196647683) ·
[ARM64 payload](https://github.com/p4kx-org/p4kx/actions/runs/45993359530/artifacts/15195919421)

The same merge passed the CI X11 and HiDPI Wayland frame checks on each CPU.
[AMD64 CI receipt](https://github.com/p4kx-org/p4kx/actions/runs/45993359457/artifacts/15196697289) ·
[ARM64 CI receipt](https://github.com/p4kx-org/p4kx/actions/runs/45993359457/artifacts/15195779253)
[Other CI stages](supported-platforms.md) have their own outcomes.

On PR #1117 head 2745c65bd and tested merge b69111430413a2102276a08b251717b2ef27f7e3,
both native consumers executed all four package formats at package version 0.4.2.
Their logs record the launcher checks, software-rendered desktop frames and Documents portal
grants. The uploaded payload IDs agree with the GitHub artifact metadata.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46364674558/job/141678701229) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46364674558/job/141678701203) ·
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46364674558/artifacts/15353302451) ·
[ARM64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46364674558/artifacts/15353312460)

At PR #1117 head `3d9cb319a` and tested merge
`149878f54861f93cb0fcae85b8e31771249d8adc`, both native Linux jobs ran the
tar.gz, AppImage, deb and Flatpak packages at version `0.4.2`. They exercised
each packaged application's launcher, software-rendered frames and Documents
portal grants. Each target published its executed package payload.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46429621984/job/141906091652) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46429621984/job/141906091586) ·
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46429621984/artifacts/15385434717) ·
[ARM64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46429621984/artifacts/15386594400)

The X11 and Weston HiDPI Wayland tests passed on both native Linux targets
for the same test merge in CI.
[AMD64 CI job](https://github.com/p4kx-org/p4kx/actions/runs/46429621397/job/141893515060) ·
[ARM64 CI job](https://github.com/p4kx-org/p4kx/actions/runs/46429621397/job/141892810110)

Release run 46489459522 tested PR #1117 merge
`19f1206aa1d09089fd467f9d8c536a834cb1d6cd` with package version `0.4.2`.
Both native consumers executed the tar.gz, AppImage, deb and Flatpak launchers
and passed the software-rendered desktop frames and Documents-portal grants.
Both jobs uploaded the executed release payload for their target.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46489459522/job/142119526553) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46489459522/job/142119526682) ·
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46489459522/artifacts/15414702291) ·
[ARM64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46489459522/artifacts/15412854000)

Release run 46543153302 tested merge
`8f3c46e9c93fbfad4e2e2a07575ffa1ff9f02ca7` with package version `0.4.2`.
Both native Linux consumers executed tar.gz, AppImage, deb and Flatpak
launchers, checked software-rendered desktop frames and exercised Documents
portal grants. Each published its executed target payload.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46543153302/job/142301908554) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46543153302/job/142301908715) ·
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46543153302/artifacts/15438664832) ·
[ARM64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46543153302/artifacts/15438808978)

Release run `46566489977` tested PR #1117 head `f4fabc04d` at merge
`891044b501f39c4ad9e7f1d048d566c5b1a7656a`. Both native Linux consumers passed.
Their `executed-packages.json` receipts identify the merge, the native target and
package version `0.4.2`. The jobs exercised tar.gz, AppImage, deb and Flatpak,
including AppImage direct FUSE launch, software-rendered desktop frames and
Documents-portal grants. Each target published its executed package payload.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46566489977/job/142380182638) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46566489977/job/142380182579) ·
[AMD64 receipt](https://github.com/p4kx-org/p4kx/actions/runs/46566489977/artifacts/15450596051) ·
[ARM64 receipt](https://github.com/p4kx-org/p4kx/actions/runs/46566489977/artifacts/15450342023) ·
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46566489977/artifacts/15450706224) ·
[ARM64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46566489977/artifacts/15450377000)

The linked PR checks at `f4fabc04d` passed the native X11, HiDPI Wayland and
audio-unavailable fixtures on both CPUs. The desktop frames used the hosted
software renderer. [Paired native CI](https://github.com/p4kx-org/p4kx/actions/runs/46566489982)

Release run `46605527714` used merge
`ee63dd6d1e5cfb4e969ee5c68764d6784cc54b7a`. Both Linux producers built their
packages. The AMD64 consumer completed the package checks and published its
executed payload. The ARM64 consumer failed during Documents portal teardown
when a process exited during a `/proc/<pid>/stat` read. The correction handles
Linux `ESRCH` as a vanished process and keeps other I/O failures visible.
The local synthetic fixture covers the observed error.
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46605527714/artifacts/15468656468) ·
[ARM64 consumer](https://github.com/p4kx-org/p4kx/actions/runs/46605527714/job/142517074508)

Release run `46623628285` verified native Linux AMD64 and ARM64 at merge
`e885e220fbce164c24904ead35258f28a19c3c93` from signed head `a41a41b61`.
Both consumers exercised tar.gz, AppImage, deb and Flatpak launchers. The
ARM64 consumer passed the synthetic process-identity regression and the
real Stock and API 5 Documents portal checks. Its bound teardown receipts
record process exit, controller exit and FUSE mount removal for both sessions.
Both consumers published their executed packages at rehearsal version `0.4.2`.
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46623628285/artifacts/15479111748) ·
[ARM64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46623628285/artifacts/15478612631) ·
[ARM64 portal receipts](https://github.com/p4kx-org/p4kx/actions/runs/46623628285/artifacts/15479641848)

Release run `46641033155` also verified both native CPUs at merge
`0ef8a0fe8233bd2e0af58706e1227691a4f2a644` from signed head `b0e25ae5a`.
Both consumers published their executed `0.4.2` rehearsal payloads. The
ARM64 portal receipts again established clean application and controller
exit and FUSE unmount for the Stock and API 5 sessions.
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46641033155/artifacts/15487837829) ·
[ARM64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46641033155/artifacts/15487518400) ·
[ARM64 portal receipts](https://github.com/p4kx-org/p4kx/actions/runs/46641033155/artifacts/15487293457)

Release run `46659099698` at merge `fc0bcf02a65d2a3136e5fd274182693cd2ca1fb2`
completed native AMD64 application compilation and its Mesa adapter check. The AMD64
AppImage build stopped after APT lost its connection while retrieving the original and
Debian archives for `libffi=3.4.6-1build1`. The matching Linux ARM64 producer completed.
The APT contract verifies the scoped retry arguments and terminal failure handling.
[AMD64 producer](https://github.com/p4kx-org/p4kx/actions/runs/46659099698/job/142683868838)

Release run `46714272427` completed both native Linux producer and consumer
jobs at merge `5970165589e83d6faabf2bd5f14ed6a1b752af85` from signed head
`8427b19d17`. Both consumers finished the native package, desktop and Documents
portal checks and published their executed `0.4.2` rehearsal payloads.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46714272427/job/142917710749) ·
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46714272427/artifacts/15530820086) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46714272427/job/142917710760) ·
[ARM64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46714272427/artifacts/15527724127)

Release run `46771034809` verified both native Linux consumers at merge
`c7a8b1b9b31cba6bfa3bc43c96653c5ec68b2db3`. Each consumer recorded successful
GUI frames for tar.gz, deb, Flatpak and AppImage both with and without FUSE.
Each architecture published its `0.4.2` rehearsal payload.
[AMD64 runtime receipts](https://github.com/p4kx-org/p4kx/actions/runs/46771034809/artifacts/15555106903) ·
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46771034809/artifacts/15555297495) ·
[ARM64 runtime receipts](https://github.com/p4kx-org/p4kx/actions/runs/46771034809/artifacts/15554627381) ·
[ARM64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46771034809/artifacts/15554682311)

Release run `46786757136` verified merge
`e4fc9d3c917ed27ade6888167d739b0ffabbd0c5` from signed head `f2620acd5`.
Both native Ubuntu 24.04.5 consumers executed tar.gz, AppImage, deb and Flatpak.
Their `executed-packages.json` receipts cover each package on its matching CPU,
including AppImage FUSE, Documents portal access and the deb and Flatpak
lifecycles. All four package formats for each CPU were retained as `0.4.2`
rehearsal artifacts. The full release matrix remained incomplete after the
Windows AMD64 MSI job was cancelled.
[AMD64 package artifact](https://github.com/p4kx-org/p4kx/actions/runs/46786757136/artifacts/15561194523) ·
[AMD64 execution logs](https://github.com/p4kx-org/p4kx/actions/runs/46786757136/artifacts/15562975353) ·
[ARM64 package artifact](https://github.com/p4kx-org/p4kx/actions/runs/46786757136/artifacts/15560919881) ·
[ARM64 execution logs](https://github.com/p4kx-org/p4kx/actions/runs/46786757136/artifacts/15561129443)

CI run `46833201108` verified PR #1117 head `4f796c5e7` at merge
`d066e1035ca4e7e5ec2915ac29163350f521269c`. Both native Linux CPUs passed both
Nextest partitions, doctests, lint and schema checks. Their first partitions
also passed the synthetic CLI and MCP checks, GUI frame checks under X11/Xvfb
and HiDPI Weston/Wayland, and the Mesa software-adapter check.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46833201108/job/143300081306) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46833201108/job/143300984358) ·
[AMD64 runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46833201108/artifacts/15582212716) ·
[ARM64 runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46833201108/artifacts/15583241328)

Release run `46833201890` exercised packages from the same merge on both native
Linux CPUs at rehearsal version `0.4.2`. The two consumers passed the source-bound
tar.gz, AppImage, deb and Flatpak launch checks for all three applications, including
software-rendered GUI frames, AppImage with and without FUSE, Documents portal grants,
and deb and Flatpak upgrade and removal. Both consumers published their execution
receipts and package payloads.
[AMD64 execution logs](https://github.com/p4kx-org/p4kx/actions/runs/46833201890/artifacts/15582963362) ·
[AMD64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46833201890/artifacts/15583755577) ·
[ARM64 execution logs](https://github.com/p4kx-org/p4kx/actions/runs/46833201890/artifacts/15582483466) ·
[ARM64 payload](https://github.com/p4kx-org/p4kx/actions/runs/46833201890/artifacts/15583630667)

CI run `46870500315` exercised PR #1117 head `3919dd871` at merge
`b9a179f1b42c9f64f9ef5f315ca5201cfa1f8337`. Both Linux CPUs passed both
Nextest partitions, doctests and the schema and concurrency checks. The
first partitions executed the synthetic CLI and MCP checks, GUI frames
under X11/Xvfb and 2× Weston/Wayland, Mesa software-adapter verification
and the missing-audio-device fixture. Both lint jobs failed the source-size
gate on the same two Rust test modules. Commit `d2542c0d2` splits both modules.
The final candidate needs a complete successful CI run.
[AMD64 job](https://github.com/p4kx-org/p4kx/actions/runs/46870500315/job/143432210257) ·
[ARM64 job](https://github.com/p4kx-org/p4kx/actions/runs/46870500315/job/143431860580) ·
[AMD64 runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46870500315/artifacts/15601175779) ·
[ARM64 runtime receipt](https://github.com/p4kx-org/p4kx/actions/runs/46870500315/artifacts/15599009429)

Release run `46870500137` used the same merge. The AMD64 AppImage build
timed out retrieving the pinned musl source from the original host.
The ARM64 producer succeeded. The paired Linux package execution required
both producers. The collector stages the exact pinned musl tarball from
the Alpine distfile mirror and verifies the digest before running the
original recipe.
[AMD64 producer](https://github.com/p4kx-org/p4kx/actions/runs/46870500137/job/143423531267) ·
[Linux package execution](https://github.com/p4kx-org/p4kx/actions/runs/46870500137/job/143444125022)

Release rehearsal `46921408393` built package version `0.4.2` at merge
`cd7962f3d693735e2ef30e316eb238f603dbb5f4`. On native AMD64 and ARM64
runners with Ubuntu 24.04.5 and glibc 2.39, the tar.gz, AppImage, deb
and Flatpak each passed CLI list, extract and convert, MCP tool discovery
and read, and GUI frame checks. The deb and Flatpak lifecycle receipts
also confirm candidate launch, profile preservation and removal.

| Native CPU | Package execution job | Runtime receipt archive |
| --- | --- | --- |
| AMD64 | `143625079284` | `15631354807` |
| ARM64 | `143625079235` | `15633070175` |

Release rehearsal `47030832766` built package version `0.4.2` at merge
`f85e76603440df27b51c8ad4b3176df775fae625` from PR #1117 head `216baa144`.
Both native Linux jobs passed launcher checks for the CLI, MCP server and GUI
from tar.gz, AppImage, deb and Flatpak. The jobs also passed software-rendered
GUI frame checks and Flatpak Documents portal grants.

| CPU | Package execution | Runtime logs | Executed packages |
| --- | --- | --- | --- |
| AMD64 | [Job](https://github.com/p4kx-org/p4kx/actions/runs/47030832766/job/144008958466) | [Logs](https://github.com/p4kx-org/p4kx/actions/runs/47030832766/artifacts/15685359650) | [Packages](https://github.com/p4kx-org/p4kx/actions/runs/47030832766/artifacts/15685742277) |
| ARM64 | [Job](https://github.com/p4kx-org/p4kx/actions/runs/47030832766/job/144008958397) | [Logs](https://github.com/p4kx-org/p4kx/actions/runs/47030832766/artifacts/15685958510) | [Packages](https://github.com/p4kx-org/p4kx/actions/runs/47030832766/artifacts/15685614417) |

The v0.5.0 pull-request package run `47052466579` built source
`b485647384281cb9ccd7237f5a085741e07bf8b3` from PR #1117 head `10ca53733`.
Both native consumers passed the real package launchers, GUI frames and
Documents portal grants and uploaded the executed package sets.

| CPU | Package execution | Executed packages |
| --- | --- | --- |
| AMD64 | [Job](https://github.com/p4kx-org/p4kx/actions/runs/47052466579/job/144084043270) | [Packages](https://github.com/p4kx-org/p4kx/actions/runs/47052466579/artifacts/15695129183) |
| ARM64 | [Job](https://github.com/p4kx-org/p4kx/actions/runs/47052466579/job/144084043366) | [Packages](https://github.com/p4kx-org/p4kx/actions/runs/47052466579/artifacts/15696056455) |

The tagged v0.5.0 candidate requires its own hosted Linux package evidence on both CPUs.

For a branch-only native Linux validation, dispatch the existing `release.yml` workflow with
`linux-only=true`. It runs preparation and both Linux producer/consumer rows. Use the branch
dispatch for a validation run and a version tag for Release publication.

```powershell
gh workflow run release.yml --repo p4kx-org/p4kx --ref codex/implement-v0.5.0 -f linux-only=true
```

The Release workflow's pull-request trigger for packaging changes runs the Linux, Windows
and macOS package checks. Publication requires a version tag and successful full-matrix gates.
