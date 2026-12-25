### Added

- Rust callers can select field contributors and read attempts with
  `SourceInventory::select_field_uses`. Standalone ship exports reuse checks
  for shared contributors while preserving the ordered JSON and NDJSON evidence.
