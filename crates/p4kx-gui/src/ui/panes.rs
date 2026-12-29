// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Insets for adjacent work areas.

use egui::{Frame, Margin};

use crate::theme::window_metrics::PANEL_INSET;
use crate::widgets::frames;

/// The enclosing panel owns the outline and egui draws each internal divider.
pub(super) const INNER: Frame = Frame {
    inner_margin: Margin::same(frames::px(PANEL_INSET)),
    ..Frame::NONE
};

/// Room for the resize handle between independently framed panels.
pub(super) const GAP_ABOVE: Margin = Margin {
    top: 6,
    ..Margin::ZERO
};
