### Added

- Read placements for several Starmap objects in one traversal with
  `read_starmap_object_placements`. Use `visit_location_placements` to process
  repeated location occurrences in order and collect their distinct physics
  grids. Both queries expose coverage and preserve physical identities.
- Single-root location and container queries count verified missing targets.
  The `traversal` status distinguishes complete coverage, proven absences
  and uncertain outcomes. Use `is_complete()` for the strict absence check.
