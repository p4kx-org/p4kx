# Keep workspace navigation clear of the header and sidebar

This decision updates the width calculations in [ADR-0235](0235-the-work-surface-fits-the-smallest-window.md).

## Decision

The workspace tabs and their overflow menu share the 12 point horizontal inset
of the content panels. Their top inset is also 12 points. The sidebar toggle
starts at the same height and has at least 8 points on either side.

A 36 point desktop target needs a 52 point rail. A 48 point touch target
needs 64 points. The rail grows with the measured toolbar target.

## Consequences

The smallest desktop window leaves 560 points for the workspace after the
52 point rail, 12 point scrollbar and two 8 point window margins. The sidebar
collapses below 860 points. Larger touch targets can require horizontal scrolling
at minimum width. The keyboard and pointer retain the same navigation targets
when the layout switches to the workspace menu.
