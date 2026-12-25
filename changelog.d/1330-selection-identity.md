### Changed

- `SourceInventory::select_uses` checks each captured source use once per
  selection, even when many fields reference it. IDs from independent
  captures still fail validation when their text matches.
