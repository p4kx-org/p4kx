// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_foundation::{ByteReader, ParseError};

/// Reads the little-endian values model chunks are made of.
pub(crate) trait ReadValues {
    /// Reads a little-endian `f32`.
    fn read_f32(&mut self) -> Result<f32, ParseError>;

    /// Reads three little-endian `f32`s.
    fn read_vec3(&mut self) -> Result<[f32; 3], ParseError>;
}

impl ReadValues for ByteReader<'_> {
    fn read_f32(&mut self) -> Result<f32, ParseError> {
        self.read_u32().map(f32::from_bits)
    }

    fn read_vec3(&mut self) -> Result<[f32; 3], ParseError> {
        Ok([self.read_f32()?, self.read_f32()?, self.read_f32()?])
    }
}

/// Converts a count read from a file to `usize`, saturating where `usize` is narrower.
pub(crate) fn to_usize(count: u32) -> usize {
    usize::try_from(count).unwrap_or(usize::MAX)
}

#[derive(Clone, Copy)]
pub(crate) enum TableTail {
    Required(usize),
    MayClip(usize),
}

/// Selects the optional IVO block from table extents and original name slots.
pub(crate) fn table_padding(
    bytes: &[u8],
    names_at: usize,
    names_len: usize,
    count: usize,
    tail: TableTail,
) -> usize {
    const PAD: usize = 32;
    let end = names_at.saturating_add(names_len);
    let trailing = match tail {
        TableTail::Required(len) | TableTail::MayClip(len) => len,
    };
    let extent = end.saturating_add(trailing);
    // Ambiguous or incomplete tables retain the padded interpretation.
    if bytes.len() < extent || bytes.len() >= extent.saturating_add(PAD) {
        return PAD;
    }
    let names_at_offset = |offset| {
        bytes
            .get(names_at.saturating_add(offset)..end.saturating_add(offset))
            .and_then(|names| named_slots(names, count))
    };
    if !matches!(names_at_offset(0), Some(NameSlots::Terminated)) {
        return PAD;
    }
    // Only a clippable tail can leave a valid padded table at this extent.
    if matches!(tail, TableTail::MayClip(_)) && names_at_offset(PAD).is_some() {
        return PAD;
    }
    0
}

enum NameSlots {
    Terminated,
    OpenLast,
}

fn named_slots(names: &[u8], count: usize) -> Option<NameSlots> {
    let mut slots = names.split_inclusive(|&byte| byte == 0);
    let mut has_text = false;
    for index in 0..count {
        let slot = slots.next()?;
        let name = slot.strip_suffix(&[0]).unwrap_or(slot);
        if name
            .iter()
            .any(|byte| byte.is_ascii_control() && !byte.is_ascii_whitespace())
        {
            return None;
        }
        if name.len() == slot.len() {
            // Without a separator, ordinary property text also looks like one open name.
            return (index > 0 && index + 1 == count).then_some(NameSlots::OpenLast);
        }
        has_text |= !name.is_empty();
    }
    (has_text && slots.flatten().all(|&byte| byte == 0)).then_some(NameSlots::Terminated)
}
