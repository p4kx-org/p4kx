### Fixed

- `ShipReader::read` and `read_tree` ignore fallback mass from an unrelated
  `PhysType` structure. Derived types in the declared family remain eligible.
  (#1329)
