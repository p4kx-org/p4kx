// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_dataforge::{DataForge, Guid, Record};

use super::CANVAS_TYPE;
use crate::error::ScreenError;

/// Resolves a unique canvas path or GUID to a physical position for [`crate::CanvasBindings`].
///
/// # Errors
/// Returns a lookup error when a candidate type is unreadable or the selector has no unique canvas.
pub fn canvas_record_index(forge: &DataForge<'_>, text: &str) -> Result<u32, ScreenError> {
    let record = if let Ok(guid) = text.trim().parse::<Guid>() {
        canvas_by_guid(forge, guid, text)?
    } else {
        canvas_by_path(forge, text)?
    };
    Ok(record.index())
}

pub(crate) fn find_canvas(forge: &DataForge<'_>, text: &str) -> Result<Guid, ScreenError> {
    let guid = match text.trim().parse::<Guid>() {
        Ok(guid) => guid,
        Err(_) => canvas_by_path(forge, text)?.guid(),
    };
    // The composer caches by GUID, even when the caller selected a unique path.
    canvas_by_guid(forge, guid, text)?;
    Ok(guid)
}

fn canvas_by_guid<'a>(
    forge: &'a DataForge<'_>,
    guid: Guid,
    text: &str,
) -> Result<Record<'a>, ScreenError> {
    let record = unique(forge.records_by_guid(guid), text, |_| Ok(true))?;
    let type_name = record.type_name()?;
    if type_name != CANVAS_TYPE {
        return Err(ScreenError::NotACanvas {
            path: record.record_path()?.to_owned(),
            type_name: type_name.to_owned(),
        });
    }
    Ok(record)
}

fn canvas_by_path<'a>(forge: &'a DataForge<'_>, text: &str) -> Result<Record<'a>, ScreenError> {
    unique(forge.records_at_path(text.trim()), text, |record| {
        Ok(record.type_name()? == CANVAS_TYPE)
    })
}

fn unique<'a>(
    records: impl Iterator<Item = Record<'a>>,
    text: &str,
    matches: impl Fn(&Record<'a>) -> Result<bool, ScreenError>,
) -> Result<Record<'a>, ScreenError> {
    let mut first = None;
    let mut count = 0;
    for record in records {
        if matches(&record)? {
            first.get_or_insert(record);
            count += 1;
        }
    }
    let record = first.ok_or_else(|| ScreenError::UnknownCanvas {
        text: text.to_owned(),
    })?;
    if count > 1 {
        return Err(ScreenError::AmbiguousCanvas {
            text: text.to_owned(),
            count,
        });
    }
    Ok(record)
}
