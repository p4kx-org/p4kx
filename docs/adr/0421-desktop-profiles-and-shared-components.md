# Preserve the P4KX desktop profile when integrating Flieder UI

**Status** Accepted. The implementation rule applies to every new UI change. The current
desktop ships the dark orange profile.
The [profile check](../design/theme-profiles.md#lokale-prüfung) exercises the proposed integration
outside the shipped binary.

## Scope

This decision supersedes the restrictions to dark mode, Lato, glow-only keyboard focus and
local widget implementation in [ADR-0006](0006-p4kx-theme-dark-and-lato-only.md). It replaces
the local-only implementation and review rules in
[ADR-0074](0074-the-p4kx-theme-is-the-design-reference.md). Their other provisions continue
to apply, including the native frame boundary. The [logo](../design/logo.md), Lato typography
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

Newly selected shared profiles use Noto Sans Regular and SemiBold through the optional
`noto-sans` feature. Switching mode or accent alone retains the selected typography.
The P4KX profile keeps the bundled Lato family. Include the relevant font licences with
each distribution and check glyphs, wrapping, table widths and keyboard focus with both families.

Use the Flieder UI package `flieder-design` for the theme list, mode resolution, colour roles,
contrast and common message identifiers. Use `flieder-egui` for both pickers, styling, focus,
keyboard interaction and live notices. Its `fluent` feature exposes the `flieder-i18n` catalogue, which
loads the common and P4KX resources, caches the control labels and formats messages with
their arguments. Retire direct bundle construction in the desktop when the dependency is
admitted. Preserve each local FTL file, the stored language tags and P4KX number formatting.

Keep these dependencies at the front end. P4KX composes the controls and supplies settings,
profile values, Lato, Archive messages and commands, row semantics and system adapters
for rendering and the native Windows frame. Keep the desktop
profile in [the local specification](../design/theme-profiles.md). A library default cannot
silently change P4KX geometry or branding.

## Integration

The local check takes the Flieder UI workspace root and builds a temporary host with
`crates/flieder-egui` as its only direct Flieder UI dependency. Production
adoption requires a versioned package, compatible egui types, a locked dependency graph,
third-party notices and the existing native checks. Keep machine paths and Git sources out of
the published dependency declaration. An isolated check can run before a package is available
from a registry. Until the required version is permitted, prepare the integration in this
isolated host and keep the new feature out of the shipped application. Follow the
[window review](../development.md#window-review) without bypassing existing approval,
security or release procedures.

A palette switch alone misses custom-painted widgets and the title bar. Migrate each surface
with its focus, hover, selection and disabled states. Enable the chooser in the application
after the four modes work across the window, the help text describes the controls and the
[acceptance checks](../design/theme-profiles.md#abnahme-im-fenster) pass. Preserve a reference
render of the existing profile to distinguish intentional accessibility improvements from
unrelated visual changes.
