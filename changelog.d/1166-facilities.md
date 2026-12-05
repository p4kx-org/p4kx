### Changed

- The SDK checks component types before decoding facility owners. It skips unrelated bodies
  when their pointer slots are readable and retains the ordinary checks for uncertain owners.
  The reader releases decoded trees between groups of owners while preserving physical
  row order and reporting unreadable records.
