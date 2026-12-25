### Added

- Rust callers can reuse field contributions across related values with
  `SourceUses::shared_origin_with_origins` and `SourceUses::origin_with_shared_origins`.
  These methods preserve the original source references and completeness checks.
