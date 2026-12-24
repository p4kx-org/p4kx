### Added

- SDK callers can read climate assets, geology assets, creatures and planet
  resources through `parsed.values_only()`. The queries retain physical matches,
  linked candidates and observed read failures without assessing field origins
  or selection completeness.
