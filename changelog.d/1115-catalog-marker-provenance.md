### Changed

- Catalog exports default to the versioned marker document. Public Catalog SDK queries return
  source states, values and `containsEncryptedSource` with an empty source inventory. Protected
  game text and schema-marked game media keep their classifications. A Full Catalog export
  supplies `sourceUsesRefs`, `sourceSetComplete` and detailed v3 source evidence.
