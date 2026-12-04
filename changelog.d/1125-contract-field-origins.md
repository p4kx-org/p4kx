### Fixed

- Contract rows, compact SDK summaries and mission board candidates expose
  `fieldOrigins` for handler settings, template previews, calculated success
  rewards and standing requirements. Existing values keep their original
  types. The SDK includes encryption markers. Full catalogs also identify
  the inputs used for each decision. Local generator sources expose the
  origin of their handler slot as `handlerIndexOrigin`. Reduced contracts
  retain the selected markers. Regenerate cached preview exports before
  validating them against the release schemas.
