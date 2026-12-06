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
    let names_fit = |start, end| {
        bytes
            .get(start..end)
            .is_some_and(|names| named_slots(names, count))
    };
    if !names_fit(names_at, end) {
        return PAD;
    }
    // Only a clippable tail can leave a valid padded table at this extent.
    if matches!(tail, TableTail::MayClip(_))
        && names_fit(names_at.saturating_add(PAD), end.saturating_add(PAD))
    {
        return PAD;
    }
    0
}

fn named_slots(names: &[u8], count: usize) -> bool {
    let mut slots = names.split_inclusive(|&byte| byte == 0);
    let mut has_text = false;
    for _ in 0..count {
        let Some((&0, name)) = slots.next().and_then(<[u8]>::split_last) else {
            return false;
        };
        if name
            .iter()
            .any(|byte| byte.is_ascii_control() && !byte.is_ascii_whitespace())
        {
            return false;
        }
        has_text |= !name.is_empty();
    }
    has_text && slots.flatten().all(|&byte| byte == 0)
}
