// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ops::Range;

use p4kx_foundation::ByteReader;

use crate::{AnimationTiming, CorruptAnimation};

const ADDITIVE: u32 = 1;
const RATE_OFFSET: usize = size_of::<u32>();
const RATE_END: usize = RATE_OFFSET + size_of::<u16>();

#[derive(Debug, Clone, Copy)]
pub(crate) enum RecordLayout {
    Aim,
    Dba901,
    CafOrDba902,
}

impl RecordLayout {
    pub(crate) const fn len(self) -> usize {
        match self {
            Self::Aim => 16,
            Self::Dba901 => 44,
            Self::CafOrDba902 => 48,
        }
    }

    const fn end_frame_offset(self) -> usize {
        match self {
            Self::Aim | Self::Dba901 => 12,
            Self::CafOrDba902 => 16,
        }
    }

    pub(crate) const fn at(self, start: u64) -> AnimationTimingCoordinates {
        AnimationTimingCoordinates {
            start,
            layout: self,
        }
    }

    pub(crate) fn read(self, bytes: &[u8]) -> Result<AnimationTiming, CorruptAnimation> {
        let mut reader = ByteReader::new(bytes);
        let flags = reader.read_u32()?;
        let frames_per_second = reader.read_u16()?;
        reader.skip(self.end_frame_offset() - RATE_END)?;
        let end_frame = reader.read_u32()?;
        if frames_per_second == 0 {
            return Err(CorruptAnimation::FrameRate);
        }
        Ok(AnimationTiming {
            additive: flags & ADDITIVE != 0,
            frames_per_second,
            end_frame,
        })
    }
}

/// End-exclusive source intervals of a clip's timing fields.
#[derive(Debug, Clone, Copy)]
pub struct AnimationTimingCoordinates {
    start: u64,
    pub(crate) layout: RecordLayout,
}

impl AnimationTimingCoordinates {
    /// Returns the flag word containing the additive bit.
    #[must_use]
    pub const fn flags(self) -> Range<u64> {
        self.start..self.start + RATE_OFFSET as u64
    }

    /// Returns the frame-rate word.
    #[must_use]
    pub const fn frame_rate(self) -> Range<u64> {
        self.start + RATE_OFFSET as u64..self.start + RATE_END as u64
    }

    /// Returns the declared last-frame word.
    #[must_use]
    pub const fn end_frame(self) -> Range<u64> {
        let start = self.start + self.layout.end_frame_offset() as u64;
        start..start + size_of::<u32>() as u64
    }
}
