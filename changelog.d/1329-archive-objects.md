### Added

- The SDK can read individual and batched Starmap object placements through
  `ArchiveValuesOnly::new(&archive)`. These reads retain terrain radii, placement
  statuses and physical failures, mark evidence as unassessed and withhold rows
  when the system traversal is incomplete.
