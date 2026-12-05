### Added

- The SDK exposes `LoadoutPort::mount_flags()` for per-slot editability and the separate
  swap-only condition. It uses the catalog counting rules and preserves the original flag
  state and encryption marker. Use `visit_items_with_default_mounts` to include counts,
  vehicle breakdowns and individual placements from a fleet survey. The ordinary
  `visit_items` query keeps its narrower scope.
