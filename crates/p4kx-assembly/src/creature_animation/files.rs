// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{EntryOrigin, EvidenceMode};

use crate::{ModelFailure, ModelProvider};

pub(super) fn read(
    models: &impl ModelProvider,
    path: &str,
    limit: u64,
    mode: EvidenceMode,
) -> (Option<EntryOrigin>, Result<Vec<u8>, ModelFailure>) {
    match mode {
        EvidenceMode::Checked => models.file_observed(path, limit),
        EvidenceMode::ValuesOnly => (None, models.file(path, limit)),
    }
}
