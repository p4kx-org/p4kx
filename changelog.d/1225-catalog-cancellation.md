### Fixed
- Catalogs: concurrent lookups can build the shared Archive path index without blocking one
  another indefinitely during starmap processing. Cancel and window shutdown stop waiting for
  a catalog that is still being prepared. A cancelled build cannot replace the chosen file.
