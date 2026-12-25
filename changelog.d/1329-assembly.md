### Added

- `EntityMaterialEffects::read_values` and `Assembly::entity_glow_values` return
  authored declarations and geometry selections with unassessed evidence.
  `ArchiveAnimationValues::from_folders` and `creature_animation_values` offer the
  same choice for clips. Identity checks, unresolved selectors and read failures
  remain visible. Package and GLB exports keep their checked reads. (#1329)
