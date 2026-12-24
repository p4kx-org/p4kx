### Added

- The SDK can read soil, terrain and particle definitions through
  `ArchiveValuesOnly::new(&archive)` without opening DataForge. The view reports
  unassessed evidence and retains physical read failures. Existing calls stay checked.
