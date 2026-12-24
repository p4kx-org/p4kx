### Added

- SDK callers can opt into `parsed.values_only()` for board candidates,
  contract scenarios, Template contexts and Broker contexts. These queries
  keep original values, links and observed failures. Template and Broker
  context reads decode one owner at a time in both modes.
