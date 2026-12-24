### Changed

- Full Item and Item source queries decode at most 32 owner trees at a time
  on the standard SDK path. Results retain their original ordering, aliases,
  localization and selection diagnostics.
