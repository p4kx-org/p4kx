### Added

- Rust callers can count and visit selected source uses with
  `SourceInventorySelection::use_count` and `SourceInventorySelection::visit_uses`.
  Full and selected origin companions stream packed rows without caching their
  restored descriptions. On full inventories and selections, `iter_uses` restores
  packed rows in pages as callers read them. Checking the iterator length
  restores no rows.
