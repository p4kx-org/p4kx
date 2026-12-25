// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::{self, Write};

use super::{OriginArtifactBinding, OriginCompanionRow, OriginOutputAddress};
use crate::{
    DecimalU64, FieldOrigin, PhysicalSource, SourceInventory, SourceInventorySelection,
    SourceUseDescription,
};

/// Writes a complete versioned field-origin companion to a prepared sink.
///
/// # Errors
/// Returns an output or serialization error and never reports completion for a partial stream.
pub fn write_origin_companion<'receipt>(
    mut writer: impl Write,
    binding: &'receipt OriginArtifactBinding,
    inventory: &'receipt SourceInventory,
    fields: impl IntoIterator<Item = (&'receipt OriginOutputAddress, &'receipt FieldOrigin)>,
) -> io::Result<()> {
    row(&mut writer, &OriginCompanionRow::header(binding))?;
    write_inventory(&mut writer, inventory)?;
    let count = write_fields(&mut writer, fields)?;
    write_end(&mut writer, inventory, count)
}

pub(crate) fn write_selected_origin_companion<'receipt>(
    mut writer: impl Write,
    binding: &'receipt OriginArtifactBinding,
    inventory: &SourceInventorySelection<'_>,
    fields: impl IntoIterator<Item = (&'receipt OriginOutputAddress, &'receipt FieldOrigin)>,
) -> io::Result<()> {
    row(&mut writer, &OriginCompanionRow::header(binding))?;
    write_sources(&mut writer, inventory.iter_sources())?;
    inventory.visit_uses(source_use_writer(&mut writer))?;
    let count = write_fields(&mut writer, fields)?;
    write_end_counts(
        &mut writer,
        inventory.iter_sources().len() as u64,
        inventory.use_count() as u64,
        count,
    )
}

fn write_fields<'receipt>(
    writer: &mut impl Write,
    fields: impl IntoIterator<Item = (&'receipt OriginOutputAddress, &'receipt FieldOrigin)>,
) -> io::Result<u64> {
    let mut count = 0_u64;
    for (address, origin) in fields {
        row(writer, &OriginCompanionRow::Field { address, origin })?;
        count = count
            .checked_add(1)
            .ok_or_else(|| io::Error::other("origin field count exceeds u64"))?;
    }
    Ok(count)
}

pub(crate) fn row(writer: &mut impl Write, row: &OriginCompanionRow<'_>) -> io::Result<()> {
    serde_json::to_writer(&mut *writer, row)?;
    writer.write_all(b"\n")
}

pub(crate) fn write_inventory(
    writer: &mut impl Write,
    inventory: &SourceInventory,
) -> io::Result<()> {
    write_sources(writer, inventory.iter_sources())?;
    inventory.visit_uses(source_use_writer(writer))
}

fn source_use_writer(
    writer: &mut impl Write,
) -> impl FnMut(&SourceUseDescription) -> io::Result<()> {
    move |source_use| row(writer, &OriginCompanionRow::SourceUse { source_use })
}

pub(crate) fn write_sources<'source>(
    writer: &mut impl Write,
    sources: impl IntoIterator<Item = &'source PhysicalSource>,
) -> io::Result<()> {
    for source in sources {
        row(writer, &OriginCompanionRow::Source { source })?;
    }
    Ok(())
}

pub(crate) fn write_end(
    writer: &mut impl Write,
    inventory: &SourceInventory,
    count: u64,
) -> io::Result<()> {
    write_end_counts(
        writer,
        inventory.source_count() as u64,
        inventory.use_count() as u64,
        count,
    )
}

pub(crate) fn write_end_counts(
    writer: &mut impl Write,
    sources: u64,
    source_uses: u64,
    fields: u64,
) -> io::Result<()> {
    row(
        writer,
        &OriginCompanionRow::End {
            sources: DecimalU64::new(sources),
            source_uses: DecimalU64::new(source_uses),
            fields: DecimalU64::new(fields),
        },
    )?;
    writer.flush()
}
