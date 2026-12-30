# Flieder workspaces and product identity

**Status** Accepted. Supersedes the startup and reset policy of
[ADR-0422](0422-flieder-dark-and-krt.md).

## Decision

Use Flieder UI 0.9.0 with the system preference for a new profile and on reset.
Use Dark without a lightness signal. Honour forced system colours first. Retain
explicit saved modes, personal accents, the KRT profile and the language. A
missing mode cannot distinguish a first start from an omitted default.

Keep the P4KX product mark intact on every platform. LucWerk is the approved
secondary sender for the project page and documents. Use the complete supplied
artwork for the actual surface. Keep game content, exported graphics and
reference renders independent of the window theme.

Use the shared desktop roles, navigation, input sizing and editor targets.
Keep selection, commands, drafts and data in P4KX. Give narrow lists
a reversible route to their details and retain the minimum 640 × 400 window.
Keep a split for wide previews and use the shared inspector for Sound details.
Use the published tab fallback until all ten roles are available together. Track the checks
in the [profile contract](../design/theme-profiles.md).

## Reversal

Revert the adapters, locked packages, reference images, profile defaults and
documentation together. Keep saved preferences and user files.
