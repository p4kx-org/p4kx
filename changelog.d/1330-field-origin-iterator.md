### Added

- `FieldOrigin::iter_source_use_refs` lets Rust callers read contributor references
  in output order without allocating a contiguous copy. Standalone ship exports
  use it when selecting provenance for JSON and NDJSON.
