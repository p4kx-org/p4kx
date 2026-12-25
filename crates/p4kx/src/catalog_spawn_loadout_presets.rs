// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use anyhow::Result;
use p4kx_export::catalog_queries::game_modes::SpawnLoadoutPreset;
use p4kx_export::catalog_queries::{
    CanonicalText, CatalogQuerySession, CatalogRecordSelection, DatasetAvailability, GameTextRef,
    ValueSelection,
};
use p4kx_extraction::{CancelToken, EvidenceMode, EvidenceStatus};
use serde::Serialize;

use super::localized_values::LocalizedValues;
use super::query_output::{StagedJson, VersionedValues};
use crate::{catalog_input, exit};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SpawnValues<'read, 'source> {
    #[serde(flatten)]
    localization: LocalizedValues<'read>,
    availability: DatasetAvailability,
    rows: &'read [SpawnLoadoutPreset<'source>],
    game_texts: &'read [CanonicalText<'source, GameTextRef>],
    selection: &'read ValueSelection,
    evidence: EvidenceStatus,
}

pub(super) fn stage(
    session: &CatalogQuerySession<'_>,
    selection: CatalogRecordSelection,
    cancel: &CancelToken,
    output: &mut StagedJson,
    mode: EvidenceMode,
) -> Result<u8> {
    let parsed = session
        .parsed(Some(cancel))
        .map_err(catalog_input::into_anyhow)?;
    match mode {
        EvidenceMode::Checked => {
            parsed.with_spawn_loadout_presets(selection, Some(cancel), |snapshot| {
                output.write(&snapshot)
            })
        }
        EvidenceMode::ValuesOnly => {
            parsed
                .values_only()
                .with_spawn_loadout_presets(selection, Some(cancel), |values| {
                    output.write(&VersionedValues::new(SpawnValues {
                        localization: LocalizedValues::new(
                            values.build.as_ref(),
                            &values.requested_languages,
                            &values.available_languages,
                            &values.localization_notes,
                        ),
                        availability: values.availability,
                        rows: &values.rows,
                        game_texts: &values.game_texts,
                        selection: &values.selection,
                        evidence: values.evidence,
                    }))
                })
        }
    }
    .map_err(catalog_input::into_anyhow)??;
    Ok(exit::SUCCESS)
}
