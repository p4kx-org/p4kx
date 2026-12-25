### Changed

- The SDK uses less memory when a large set of fields references
  the same sources. Selected observations retain their coordinates
  directly when a caller requests stable references.
