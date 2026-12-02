### Changed

- Reuse complete original Port coordinates during all-owner Loadout visits in `MarkersOnly`.
  Each owner retains its exact conversion markers and dependency states. Port and Attachment
  coordinates use separate bounded retention, with complete owner-local reads for incomplete
  sources and reads beyond the retention budget.
