### Added

- Added `p4kx catalog basetool <archive> --out <file.json.zst>` and the Rust SDK's
  `write_basetool_catalog_file` for the fixed Basetool selection. Format v1 keeps
  canonical v3 record identities, English and German text and per-value encryption
  markers. Publication verifies the selected dependencies and enforces separate
  compressed and decoded size limits. Affected Ship cells and Loadout port lists
  identify verified absent vehicle implementation and modification files. Ship
  cells retain their canonical state, value and encryption marker. Loadout
  ports retain verified unknown-class, dangling-reference and cycle diagnostics
  with the original target data. Verified empty Shop inventory files retain
  their original absent document state. A complete Shop survey retains
  canonical unscanned resolutions with a diagnostic when it observes no
  matching inventory declaration. Jump tables retain unavailable coverage and
  verified rows when the only gap is a proven missing container target. Both
  tables report the number of those missing target occurrences.
  Blueprint presentation rows retain a verified missing product target as a
  diagnostic with the original GUID and encryption marker.
  Contract and mission title rows retain a verified missing Template target
  with its original GUID and encryption marker when it is the only failed
  title selector. Unreadable sharing and legality choices retain the same
  diagnostic when that original Template target is their sole failed selector.
