// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

/// A text of the Basetool catalog entry of the Export menu and its windows, looked up in the
/// Fluent file of the current language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BasetoolText {
    /// The entry of the Export menu that asks for the Basetool catalog file.
    Action,
    /// The file type of the save dialog.
    FileFilter,
    /// The title of the progress window.
    RunningTitle,
    /// Shown while the catalog is built.
    Building,
    /// The title of the summary.
    SummaryTitle,
    /// The format of the written file; takes `format` and `version`.
    SummaryFormat,
    /// The size of the written file; takes `compressed` and `size`.
    SummarySize,
    /// The title of the window of a cancelled catalog.
    CancelledTitle,
    /// The note that the catalog was cancelled.
    Cancelled,
    /// The title of the window of a catalog that failed a publication check.
    RefusedTitle,
    /// The catalog failed a publication check; takes `reason`.
    Refused,
    /// The title of the window shown when the catalog could not be created.
    FailedTitle,
    /// The catalog could not be created; takes `path` and `reason`.
    Failed,
    /// The catalog stopped without a result; takes `path`.
    Stopped,
    /// The chosen file is the open Archive; takes `path`.
    IsArchive,
    /// The chosen file does not end in `.json.zst`; takes `path`.
    NotJsonZst,
}

impl BasetoolText {
    /// Every text, for checks of the Fluent files.
    pub const ALL: [Self; 16] = [
        Self::Action,
        Self::FileFilter,
        Self::RunningTitle,
        Self::Building,
        Self::SummaryTitle,
        Self::SummaryFormat,
        Self::SummarySize,
        Self::CancelledTitle,
        Self::Cancelled,
        Self::RefusedTitle,
        Self::Refused,
        Self::FailedTitle,
        Self::Failed,
        Self::Stopped,
        Self::IsArchive,
        Self::NotJsonZst,
    ];

    /// Returns the Fluent message id.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Action => "basetool-action",
            Self::FileFilter => "basetool-file-filter",
            Self::RunningTitle => "basetool-running-title",
            Self::Building => "basetool-building",
            Self::SummaryTitle => "basetool-summary-title",
            Self::SummaryFormat => "basetool-summary-format",
            Self::SummarySize => "basetool-summary-size",
            Self::CancelledTitle => "basetool-cancelled-title",
            Self::Cancelled => "basetool-cancelled",
            Self::RefusedTitle => "basetool-refused-title",
            Self::Refused => "basetool-refused",
            Self::FailedTitle => "basetool-failed-title",
            Self::Failed => "basetool-failed",
            Self::Stopped => "basetool-stopped",
            Self::IsArchive => "basetool-output-is-archive",
            Self::NotJsonZst => "basetool-output-not-json-zst",
        }
    }
}

impl From<BasetoolText> for super::Text {
    fn from(text: BasetoolText) -> Self {
        Self::Basetool(text)
    }
}
