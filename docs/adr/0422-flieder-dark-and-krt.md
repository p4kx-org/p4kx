# Use Flieder Dark by default and keep KRT available

**Status** The startup and reset policy is superseded by [ADR-0424](0424-flieder-workspaces.md). This decision replaces the default, density and colour source in
[ADR-0421](0421-desktop-profiles-and-shared-components.md). Its shared component boundary,
logo and typography rules continue to apply.

## Decision

P4KX starts in Flieder Dark. The product default is fixed even when the desktop reports
light mode. Users can opt into following the desktop, choose Light or choose either
contrast mode. Follow system falls back to Dark. The four palettes, input density, focus,
type and motion come from Flieder UI 0.2.0. Keep the P4KX mark and the colours of
Archive content independent of the window palette.

KRT is a separate dark profile. It uses the charcoal surfaces, orange actions and shape
tokens in the [desktop specification](../design/desktop-spec.md). Noto Sans stays in
both profiles to keep the shared desktop typography and fallback order. Personal colours
exposes the four accent presets and a custom sRGB seed outside the brand palette.

The settings file stores the chosen source, mode, original custom colour and motion
preference. Missing appearance settings mean Flieder Dark. A saved product accent
selects personal orange. Switching to KRT leaves the stored mode intact. Reset clears
the custom colour. Interface language and game preview colours remain separate.

## Platform boundary

The Windows frame adapter reads the system contrast flag and colours, client animation
preference and touch capacity. Its read-only calls stay within the Windows module
covered by the existing unsafe-code exception. Failed preference queries leave the
application choices in effect. Forced colours override the window and text pair,
links and selected text on the selection fill. Custom-painted rows keep a visible
selection marker. System animation suppression takes precedence over application
motion. Neither override is written to settings. Other hosts supply the lightness and
touch information available through the window context.

## Layout and verification

Domain tables already paint row dividers and allocate padding inside each row.
Count both once so keyboard movement and virtual scrolling use the same stride.
Let export groups share a row only when both columns fit. Keep the footer outside
the scrolling body. The [profile checks](../design/theme-profiles.md#lokale-prüfung)
cover live switching, stored choices, contrast and focus. Native speech and physical
touch require separate verification.
