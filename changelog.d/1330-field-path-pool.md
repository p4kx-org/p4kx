### Added

- Rust callers can use `FieldPathPool::compact` to share equal paths across
  completed `FieldOrigins` maps. Checked standalone ship builds share these
  paths across the fleet while retaining each field's own evidence.
