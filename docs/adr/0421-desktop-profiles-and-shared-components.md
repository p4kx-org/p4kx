# Preserve the P4KX desktop profile when integrating Flieder UI

**Status** Accepted. [ADR-0422](0422-flieder-dark-and-krt.md) supersedes the default,
density and colour source. The desktop uses the published Flieder UI packages.
The [profile check](../design/theme-profiles.md#lokale-prüfung) runs in the GUI crate.

## Scope

This decision supersedes the restrictions to dark mode, Lato, glow-only keyboard focus and
local widget implementation in [ADR-0006](0006-p4kx-theme-dark-and-lato-only.md). It replaces
the local-only implementation and review rules in
[ADR-0074](0074-the-p4kx-theme-is-the-design-reference.md). Their other provisions continue
to apply, including the native frame boundary. The [logo](../design/logo.md), shared Noto Sans typography
and [surface and control roles](0415-desktop-surfaces-and-control-states-have-distinct-theme-tokens.md)
remain requirements for the P4KX profile.

## Decision

Flieder UI owns all UI building blocks and their behaviour, including custom widgets,
variants, UX patterns, theme logic, Fluent helpers and accessibility. This applies from
the first consumer. Inspect and reuse the supported API. Implement, test and document
missing or changed behaviour in Flieder UI first. Move affected behaviour out of existing
local widgets when changing them. Do not copy widgets or bypass the API with local overrides.

Separate mode from accent. Support Dark, Light, Dark Contrast and Light Contrast. A user can
follow the system or choose a fixed mode. Existing installations without a stored preference
retain Dark and P4KX orange. Preserve explicit choices across upgrades and system changes.
Deep violet is a first-class alternative. Additional custom accents are resolved to legible
colours before use. Status, data categories and brand artwork have separate roles.

All profiles use Noto Sans Regular and SemiBold from the `noto-sans` feature.
Include the font licence in the distribution and check glyphs, wrapping, table widths
and keyboard focus in both languages.

Use the Flieder UI package `flieder-design` for the theme list, mode resolution, colour roles,
contrast and common message identifiers. Use `flieder-egui` for both pickers, styling, focus,
keyboard interaction and live notices. Its `fluent` feature exposes the `flieder-i18n` catalogue, which
loads the common and P4KX resources, caches the control labels and formats messages with
their arguments. Preserve each local FTL file, the stored language tags and P4KX number formatting.

Keep these dependencies at the front end. P4KX composes the controls and supplies settings,
profile values, Archive messages and commands, row semantics and system adapters
for rendering and the native Windows frame. Keep the desktop
profile in [the local specification](../design/theme-profiles.md). A library default cannot
silently change P4KX geometry or branding.

## Integration

The GUI depends on a pinned registry release of `flieder-egui`. Its re-exports provide
the design and catalogue APIs. The GUI test suite checks the same packages as the application.
Use a locked dependency graph, third-party notices and the existing native checks.
Keep machine paths and Git sources out of the published dependency declaration.
Follow the [window review](../development.md#window-review) and the existing dependency,
security and release procedures.

Custom painters use the resolved palette for the duration of a window paint pass.
Update the native Windows frame when the resolved mode changes. Preserve keyboard focus,
input state and the original sRGB seed. Verify the [acceptance checks](../design/theme-profiles.md#abnahme-im-fenster)
and compare the renders with the product default.
