// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_dataforge::{DataForge, Guid, Record};

use super::{ForgePalettes, PaletteFailure, PaletteRead};
use crate::path_match;

const MANUFACTURER: &str = "Libs/Foundry/Records/TintPalettes/Vehicles/Manufacturer/";
const BRAND: &str = "Libs/Foundry/Records/TintPalettes/Brand/";

pub(super) fn select(
    provider: &ForgePalettes<'_>,
    path: &str,
) -> Result<PaletteRead<Guid>, PaletteFailure> {
    use super::PaletteProvider;

    let Some(suffix) = vehicle_suffix(path) else {
        return provider.guid_at_observed(path);
    };
    let forge = provider.forge;
    let record = match unique_record(forge, path)? {
        Some(record) => record,
        None => {
            unique_record(forge, &format!("{BRAND}{suffix}"))?.ok_or(PaletteFailure::Missing)?
        }
    };
    super::check_type(&record)?;
    if forge.records_by_guid(record.guid()).nth(1).is_some() {
        return Err(super::unreadable("the selected palette GUID is ambiguous"));
    }
    Ok(super::selection(record))
}

fn unique_record<'forge>(
    forge: &'forge DataForge<'forge>,
    path: &str,
) -> Result<Option<Record<'forge>>, PaletteFailure> {
    let mut records = forge.records_at_path(path);
    let first = records.next();
    if records.next().is_some() {
        return Err(super::unreadable(format!("multiple Records at {path}")));
    }
    Ok(first)
}

fn vehicle_suffix(path: &str) -> Option<&str> {
    if !path_match::starts_with_path(path, MANUFACTURER) {
        return None;
    }
    let suffix = path.get(MANUFACTURER.len()..)?;
    let mut segments = suffix.split(['/', '\\']);
    let (brand, vehicle, name) = (segments.next()?, segments.next()?, segments.next()?);
    let stem = match name.rsplit_once('.') {
        Some((stem, extension)) if extension.eq_ignore_ascii_case("xml") => stem,
        _ => name,
    };
    let valid = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    };
    (segments.next().is_none() && [brand, vehicle, stem].into_iter().all(valid)).then_some(suffix)
}
