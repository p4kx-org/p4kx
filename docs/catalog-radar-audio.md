# Radar audio configuration

`configurations.radarAudio` contains the physical root Archive Entries at
`Data/Libs/GameAudio/RadarAudioData.xml` with an unqualified `RadarAudioData` root.
The exact path accepts ASCII case variants and either separator. Repeated physical
Entries remain separate rows in directory order. The Catalog Filter applies to this
dataset. A selected Entry with an unreadable or invalid body is an export failure.

The ordered authored elements retain physical positions, exact qualified names,
ordered attributes and namespace declarations, and direct text. Typed fields cover
the default zoom range, category name and integral value, display time, starting
alpha, and sound-event slot name and value. Missing, explicit empty, and invalid
attributes have distinct states. The category value retains its exact integral
token including sign and leading zeros. Duplicate declarations of a recognised
field are invalid for the typed view and remain individually available in the
authored tree. Every value carries its own source and encryption evidence.

A sound-event element includes a sourced `bindingStatus` of `missingValue`,
`emptyValue`, `invalidValue`, or `unprovenSelector`. A nonempty slot supplies a
bare string. The authored hierarchy supplies no target selector or namespace for
that string. Candidate name comparisons alone cannot establish a runtime binding.
The status provenance covers the declaration of the slot and its value. A matching
switch state or Wwise value describes that control's value. A sound binding
requires an authored link to a compatible event target.
Querying this dataset reads the selected configuration XML Entries and directory
metadata without scanning other audio definitions, DataForge, media, or soundbanks.

`catalog_queries::radar_audio::read_radar_audio` accepts all canonical occurrences
or one physical root Entry index. It returns the canonical rows, observed physical
scope, encryption markers, and failed read and projection counts. Its
source inventory is empty. Full Catalog files retain the physical evidence.

The installed witness compares the decoded source tree, exact sound-slot
positions, and origin receipts with the internal Full reader used for verification. Set `P4KX_DATA_P4K`
and `P4KX_RADAR_AUDIO_BUILD_CHANGE` to the installed Archive and its Build
change number. Run
`cargo test --locked -p p4kx-export --lib installed_radar_audio_reconciles_ordered_sound_slots_and_selector_coverage -- --ignored --nocapture`.

For same-Build SDK parity with a completed normal Catalog, set `P4KX_DATA_P4K`
and `P4KX_CATALOG_MEASUREMENT_DIR` to the original Archive and its measurement.
Run the ignored test
`real_archive_radar_audio_sdk::installed_radar_audio_sdk_matches_the_same_complete_catalog`
in the `p4kx-export` `real_archive` integration suite. It streams the compressed
Catalog and compares each ordered row, value and immediate encryption marker
with the public SDK. It validates the Full origin fields before comparing the
markers and checks that the public SDK has an empty source inventory. Runtime target binding needs separate source evidence.
