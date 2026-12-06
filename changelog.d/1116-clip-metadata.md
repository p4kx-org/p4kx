### Fixed

- Read DBA 0x901 clip timing and names. Metadata byte slices can contain 44 or 48 bytes.
  The owned animation header uses a boxed slice.
- Reject truncated CAF and DBA headers and controller tables at the chunk boundary.
  Animation keys can still use a shared pool beyond the chunk.
