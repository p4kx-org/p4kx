### Changed

- Contract summaries and detailed queries reuse inspected generator fields and authored
  property sets while resolving dependencies. Loadout XML selectors combine compact markers
  directly. The serial visitor keeps its single-owner read behavior.
- Contract and mission location queries skip building unused Tag tables. Tag path queries
  create rows only for the selected paths while checking the entire graph.
