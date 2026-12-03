### Changed

- Speed up complete Catalog field indexing by reusing the number of values in each DataForge
  Record tree. Rust callers can read this count with `RecordTree::materialized_value_count()`.
