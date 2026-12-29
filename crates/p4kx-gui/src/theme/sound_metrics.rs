// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! The metrics of the WEM list of a soundbank in the Audio tab, taken from the `soundbankList`
//! entry of `docs/design/p4kx-desktop-spec.json`.

use super::desktop::{BUTTON_XS_HEIGHT, PREVIEW_PATH_HEIGHT, ROW_HEIGHT};
use super::tokens::TOUCH_TARGET;

/// The rows of the list that stay visible while a WEM is selected.
pub const SOUNDBANK_VISIBLE_ROWS: f32 = 4.0;
/// The height of the facts bar, about 32.
pub(super) const FACTS_HEIGHT: f32 = 32.0;
/// The vertical padding of the preview body around the controls, twice 8.
const CONTROLS_PADDING: f32 = 16.0;
/// What the panel adds around its content: the resize gap, the frame padding and the rules,
/// measured in a render of the list.
pub(super) const PANEL_CHROME: f32 = 37.0;
/// The default height of the preview while it lists the WEMs of a soundbank: the tab bar, the path
/// line, the facts bar, the controls, the head and [`SOUNDBANK_VISIBLE_ROWS`] rows.
pub const PREVIEW_SOUNDBANK_HEIGHT: f32 = ROW_HEIGHT.mul_add(
    1.0 + SOUNDBANK_VISIBLE_ROWS,
    TOUCH_TARGET + PREVIEW_PATH_HEIGHT + FACTS_HEIGHT + CONTROLS_PADDING + BUTTON_XS_HEIGHT,
) + PANEL_CHROME;
/// The width of the widest ten-digit ID including padding.
pub const SOUND_ID_COLUMN: f32 = 105.0;
/// The initial width of the widest codec or loading state including padding.
pub const SOUND_CODEC_COLUMN: f32 = 115.0;
/// The initial width of the longest duration including padding.
pub const SOUND_DURATION_COLUMN: f32 = 100.0;
/// The minimum width of a resizable column.
pub const SOUND_COLUMN_MIN: f32 = 80.0;
/// The initial width of a forty-character sample name.
pub const SOUND_NAME_COLUMN: f32 = 308.0;
/// The initial width of the longest translated state or heading.
pub const SOUND_STATE_COLUMN: f32 = 142.0;
/// The initial width of the default language with its translated fallback mark.
pub const SOUND_LANGUAGE_COLUMN: f32 = 166.0;
