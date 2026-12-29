// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde::{Deserialize, Serialize};

/// The saved lightness and contrast policy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DisplayMode {
    /// Follow the desktop lightness.
    System,
    /// Use the product default.
    #[default]
    Dark,
    /// Use light surfaces.
    Light,
    /// Use dark surfaces with increased contrast.
    DarkContrast,
    /// Use light surfaces with increased contrast.
    LightContrast,
}

/// The active colour source, independent of the last custom seed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Accent {
    /// Use the Flieder brand palette for the chosen mode.
    #[default]
    Flieder,
    /// Use the dark KRT desktop, retaining the chosen mode for other profiles.
    Krt,
    /// Use the personal orange preset.
    Product,
    /// Use a named preset with this original sRGB value.
    Preset([u8; 3]),
    /// Use the editable colour.
    Custom,
}

/// Preferred control size before applying input device constraints.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ControlDensity {
    /// Follow the available input devices.
    #[default]
    Automatic,
    /// Use smaller desktop controls.
    Compact,
    /// Use regular desktop controls.
    Comfortable,
    /// Request large touch targets.
    Touch,
}

/// Window preferences before adjusting colours for legibility.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    /// Preferred size, independent of the colour profile.
    pub density: ControlDensity,
    /// The chosen display mode.
    pub mode: DisplayMode,
    /// The selected accent source.
    pub accent: Accent,
    /// The last custom seed, retained when selecting a preset.
    pub custom: Option<[u8; 3]>,
    /// Whether to suppress animated transitions.
    pub reduce_motion: bool,
}

impl Appearance {
    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
    }
}
