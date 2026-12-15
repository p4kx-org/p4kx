### Added

- The Rust SDK can read compact ship, manufacturer and part indices and visit
  nested equipment slots on the same parsed Archive. The ship index can include
  Store slugs in the same pass. These calls skip interior placements and Catalog
  JSON generation.
- The SDK location visitor can select Catalog Contract Templates without
  loading the full Template context or scanning Generator and Broker bodies.
