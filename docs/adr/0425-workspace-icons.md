# Workspace icons and return focus

**Status** Accepted. Completes the tab policy in [ADR-0424](0424-flieder-workspaces.md).

## Decision

Use the published Flieder UI 0.11.2 packages with the native `icons`,
`fluent` and `noto-sans` features. Assign one Tabler role per WorkTab.
Retain the translated names, language-independent identifiers and the
P4KX product mark. Include the icon licence in the generated notices.

Measure the menu titles, tabs and page heading in the active style. Keep
the [compact insets](0423-workspace-navigation-clearance.md) in the separate
navigation row. Give the shared header the eight-point mark gap
independently of the control density. Reserve only the menu commands
and their internal gaps. Use top placement when opening a narrow Entity
inspector below the filters. Leave subsequent scrolling to the user.
Disable the detail command without a selection. Use the shared return
action to restore focus and scroll position when the opener is still present.

Use the document heading role for the bilingual guide. Keep the headings
independent of user-selected window colours and retain the text editions.

## Reversal

Revert the icons, header, detail routes, guide sources and generated
outputs together with the package pins. Saved settings need no conversion.
