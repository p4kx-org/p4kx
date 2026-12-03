### Added

- The Rust SDK reports `LoadoutVisitSummary::owners_with_incomplete_dependencies`
  after serial and parallel visits. It counts each affected physical owner once,
  including owners without a Loadout row.
