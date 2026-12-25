### Fixed

- Values-only SDK reads flag slot owners, parts and Store mappings as
  unassessed on each row and on the result, including empty selections.
  Part and Store rows retain this marker when serialized to JSON.
