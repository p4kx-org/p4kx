// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Checked record and pose ranges of a directional blend image.

use std::ops::Range;

/// Chunk type of a directional blend image.
pub const DIRECTIONAL_IMAGE_TYPE: u32 = 0x6B8D_F259;
/// Supported directional blend chunk version.
pub const DIRECTIONAL_IMAGE_VERSION: u32 = 0x901;

const ROOT: &[u8] = b"Animations";
/// Size of the zero-padded path in bytes.
pub const PATH_LENGTH: usize = 256;

/// A validated path and its field in the original image.
pub struct DirectionalPath<'a> {
    /// Path relative to Data.
    pub text: &'a str,
    /// Entire field including padding.
    pub range: Range<u64>,
}

/// Returns the AIM path of a valid, padded field.
#[must_use]
pub fn path_text(field: &[u8; PATH_LENGTH]) -> Option<&str> {
    let (root, tail) = field.split_first_chunk::<{ ROOT.len() }>()?;
    if !root.eq_ignore_ascii_case(ROOT) || !matches!(tail.first(), Some(b'/' | b'\\')) {
        return None;
    }
    let nul = field.iter().position(|byte| *byte == 0)?;
    let (text, padding) = field.split_at_checked(nul)?;
    if !padding.iter().all(|byte| *byte == 0) {
        return None;
    }
    let text = std::str::from_utf8(text).ok()?;
    let (path, extension) = text.rsplit_once('.')?;
    (path.len() > ROOT.len() + 1
        && extension.eq_ignore_ascii_case("aim")
        && !path.chars().any(char::is_control))
    .then_some(text)
}

const WORD: usize = size_of::<u32>();
const PATH_AT: usize = 2 * WORD;
const CRC_AT: usize = PATH_AT + PATH_LENGTH;
const TAIL_AT: usize = CRC_AT + WORD;

/// A length-prefixed sequence of directional records.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub struct DirectionalRecords<'a> {
    bytes: &'a [u8],
    start: u64,
    count: usize,
}

/// One bounded record and its original coordinates.
#[non_exhaustive]
pub struct DirectionalRecord<'a> {
    /// Bytes including the length word.
    pub bytes: &'a [u8],
    /// Extent in the original image.
    pub range: Range<u64>,
    /// Inclusive length in bytes.
    pub byte_length: u32,
    /// Second word of the record.
    pub header_word: u32,
    /// Range of the original path including padding.
    pub path_field: Range<u64>,
    /// Stored hash of the AIM path.
    pub aim_path_crc32: u32,
    /// Bytes following the path checksum.
    pub opaque_tail: Range<u64>,
    /// Decoded path when valid.
    pub path: Option<DirectionalPath<'a>>,
}

impl<'a> DirectionalRecords<'a> {
    /// Checks the count against the available bytes at the given image offset.
    #[must_use]
    pub fn new(bytes: &'a [u8], start: u64) -> Option<Self> {
        start.checked_add(bytes.len() as u64)?;
        let count = u32::from_le_bytes(*bytes.first_chunk::<WORD>()?) as usize;
        let records = bytes.get(WORD..)?;
        if count > records.len() / TAIL_AT {
            return None;
        }
        Some(Self {
            bytes: records,
            start: start + WORD as u64,
            count,
        })
    }

    /// Returns the declared record count.
    #[must_use]
    pub const fn count(self) -> usize {
        self.count
    }

    /// Returns the count field.
    #[must_use]
    pub const fn header(self) -> Range<u64> {
        self.start - WORD as u64..self.start
    }

    /// Visits bounded records and returns whether they exhaust the payload.
    ///
    /// # Errors
    /// Propagates an error from the visitor.
    pub fn visit<E>(
        mut self,
        mut visit: impl FnMut(usize, DirectionalRecord<'a>) -> Result<(), E>,
    ) -> Result<bool, E> {
        for ordinal in 0..self.count {
            let Some(record) = self.next_record() else {
                return Ok(false);
            };
            visit(ordinal, record)?;
        }
        Ok(self.bytes.is_empty())
    }

    fn next_record(&mut self) -> Option<DirectionalRecord<'a>> {
        let byte_length = word(self.bytes, 0)?;
        let length = byte_length as usize;
        if length < TAIL_AT || !length.is_multiple_of(WORD) {
            return None;
        }
        let (record, remaining) = self.bytes.split_at_checked(length)?;
        let start = self.start;
        let end = start + length as u64;
        let path_field = start + PATH_AT as u64..start + CRC_AT as u64;
        let original: &[u8; PATH_LENGTH] = record.get(PATH_AT..CRC_AT)?.try_into().ok()?;
        let path = path_text(original).map(|text| DirectionalPath {
            text,
            range: path_field.clone(),
        });
        self.bytes = remaining;
        self.start = end;
        Some(DirectionalRecord {
            bytes: record,
            range: start..end,
            byte_length,
            header_word: word(record, WORD)?,
            path_field,
            aim_path_crc32: word(record, CRC_AT)?,
            opaque_tail: start + TAIL_AT as u64..end,
            path,
        })
    }
}

fn word(bytes: &[u8], start: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*bytes.get(start..)?.first_chunk()?))
}

const ORIENTATION_AT: usize = 288;
const GRID_AT: usize = 320;
const COUNT_AT: usize = 2_156;
const POSE_HEADER_BYTES: usize = 3 * WORD;
const QUATERNION_BYTES: usize = 4 * size_of::<f32>();
const VECTOR_BYTES: usize = 3 * size_of::<f32>();
const EXTENSION_BYTES: usize = 552;

/// Pose blocks framed within a directional record.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub struct DirectionalPoseBlocks<'a> {
    tail: &'a [u8],
    start: u64,
    /// Number of source poses.
    pub pose_count: u32,
    /// Number of trailing extension blocks.
    pub extension_count: u32,
    /// Third word of the pose header.
    pub header_word: u32,
}

/// Static fields preceding the pose arrays.
#[non_exhaustive]
pub struct DirectionalFixedPoseRanges {
    /// First orientation quaternion.
    pub first_orientation: Range<u64>,
    /// Second orientation quaternion.
    pub second_orientation: Range<u64>,
    /// Row-major cells of the polar grid.
    pub polar_grid: Range<u64>,
}

/// Arrays of one source pose.
#[non_exhaustive]
pub struct DirectionalPoseBlock {
    /// Local rotations.
    pub entries4: PoseArray,
    /// Local translations.
    pub entries3: PoseArray,
}

/// A counted array in a pose block.
#[non_exhaustive]
pub struct PoseArray {
    /// Number of values.
    pub count: u32,
    /// The original count field.
    pub count_range: Range<u64>,
    /// The packed values.
    pub values: Range<u64>,
}

impl<'a> DirectionalPoseBlocks<'a> {
    /// Checks the pose header and reserves the declared extension bytes.
    #[must_use]
    pub fn new(record: &DirectionalRecord<'a>) -> Option<Self> {
        let path_at = usize::try_from(record.path_field.start - record.range.start).ok()?;
        let pose_header = path_at.checked_add(COUNT_AT)?;
        let original = record.bytes.get(pose_header..)?;
        let words = original
            .first_chunk::<POSE_HEADER_BYTES>()?
            .as_chunks::<WORD>()
            .0;
        let [pose_count, extension_count, header_word] = words else {
            return None;
        };
        let pose_count = u32::from_le_bytes(*pose_count);
        let extension_count = u32::from_le_bytes(*extension_count);
        let extension_bytes = (extension_count as usize).checked_mul(EXTENSION_BYTES)?;
        let body = original.get(POSE_HEADER_BYTES..)?;
        let pose_len = body.len().checked_sub(extension_bytes)?;
        let tail = body.get(..pose_len)?;
        if pose_count as usize > tail.len() / (2 * WORD) {
            return None;
        }
        Some(Self {
            tail,
            start: record.range.start + (pose_header + POSE_HEADER_BYTES) as u64,
            pose_count,
            extension_count,
            header_word: u32::from_le_bytes(*header_word),
        })
    }

    /// Returns the pose header.
    #[must_use]
    pub const fn header(self) -> Range<u64> {
        self.start - POSE_HEADER_BYTES as u64..self.start
    }

    /// Returns the orientation and grid fields.
    #[must_use]
    pub const fn fixed_ranges(self) -> DirectionalFixedPoseRanges {
        let path = self.header().start - COUNT_AT as u64;
        let first = path + ORIENTATION_AT as u64;
        let second = first + QUATERNION_BYTES as u64;
        let grid = path + GRID_AT as u64;
        DirectionalFixedPoseRanges {
            first_orientation: first..second,
            second_orientation: second..grid,
            polar_grid: grid..self.header().start,
        }
    }

    /// Returns the trailing extension range.
    #[must_use]
    pub const fn extensions(self) -> Range<u64> {
        let start = self.start + self.tail.len() as u64;
        start..start + (self.extension_count as u64) * EXTENSION_BYTES as u64
    }

    /// Visits array pairs and returns whether they exhaust the pose bytes.
    ///
    /// # Errors
    /// Propagates an error from the visitor.
    pub fn visit<E>(
        mut self,
        mut visit: impl FnMut(u32, DirectionalPoseBlock) -> Result<(), E>,
    ) -> Result<bool, E> {
        for ordinal in 0..self.pose_count {
            let Some(entries4) = self.array(QUATERNION_BYTES) else {
                return Ok(false);
            };
            let Some(entries3) = self.array(VECTOR_BYTES) else {
                return Ok(false);
            };
            visit(ordinal, DirectionalPoseBlock { entries4, entries3 })?;
        }
        Ok(self.tail.is_empty())
    }

    fn array(&mut self, element_bytes: usize) -> Option<PoseArray> {
        let count = u32::from_le_bytes(*self.tail.first_chunk::<WORD>()?);
        let bytes = (count as usize).checked_mul(element_bytes)?;
        let end = WORD.checked_add(bytes)?;
        self.tail = self.tail.get(end..)?;
        let count_range = self.start..self.start + WORD as u64;
        let values = count_range.end..self.start + end as u64;
        self.start = values.end;
        Some(PoseArray {
            count,
            count_range,
            values,
        })
    }
}
