### Fixed

- JSON output from `dcb fields` and the SDK field statistics report skip per-value
  source tracking in marker mode. This reduces memory and lock contention on large inputs
  while preserving encryption markers and incomplete-read diagnostics.
