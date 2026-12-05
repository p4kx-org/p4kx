### Fixed

- Windows installer verification can finish when a descendant keeps its output
  open or the runner stops reading the console. The package summary shows the
  last available phase and any separate shell return for interrupted jobs.
  Release checks still require the original verifier result and complete evidence.
