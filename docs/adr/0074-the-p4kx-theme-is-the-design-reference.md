# The P4KX theme and `docs/design/` are the design reference

> [ADR-0421](0421-desktop-profiles-and-shared-components.md) supersedes the local-only
> implementation and review rules. Flieder UI owns new and changed UI building blocks.
> The P4KX specification and fixtures remain binding for its product profile.

Until v0.3.0 the GUI followed an external design system, read fresh from its repository before
every GUI change. The look stays exactly as it is, but the external system is no longer named or
followed: P4KX carries its own reference.

## Decision

- `p4kx_gui::theme` and `docs/design/` (the desktop spec and its machine-readable form)
  are the reference for every GUI change. No external design system is read or followed.
- The tokens, class names and fixtures carry neutral names (`planet-hurston`, `item-class-*`,
  `.modal`, `.segmented`); every value is unchanged.
- A new colour, size, spacing or radius is added to the theme and to `docs/design/` together.
- A deviation from the desktop spec is allowed only where egui or the platform forces it, never
  in colour, form or type, and is recorded in an ADR (ADR-0006 lists the forced ones).
- The wordmark-only header and the withdrawal of the glyph are superseded by ADR-0075.

## Consequences

- A change to the look is a change to this repository alone, reviewed against the desktop spec
  and a render.
- The token fixture is no longer replaced from an upstream copy; it changes with the theme.
