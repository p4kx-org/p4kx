### Added

- The Rust SDK can prepare Loadouts in parallel with `visit_loadout_owners_parallel`.
  Callers bound the number of owners in flight and receive ordered callbacks on their own thread.
