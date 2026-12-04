### Fixed

- Windows installer checks report the verifier exit even when a descendant keeps
  its output open. Artifact client preparation and progress uploads run in
  separate processes with time limits. Release checks still require the original
  verifier result and its complete evidence.
