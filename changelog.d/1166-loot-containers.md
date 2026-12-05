### Added

- Use `read_loot_containers` on an Archive, Catalog session or parsed view to
  list the complete Loot container scope in one traversal. Check
  `coverage.is_complete()` before treating a missing key as absent. The
  existing single-container lookup remains available.
