// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::{RefCell, RefMut};
use std::io::{self, Read};

use p4kx_texture::SiblingReader;

use crate::ObservedFileOrigin;
use crate::texture_parts::{PartReader, Parts};
use crate::textures::FilePartReads;

#[cfg(test)]
#[path = "texture_siblings_tests.rs"]
mod tests;

/// A part's replay buffer and the observation of the read that filled it.
pub(crate) struct CapturedPart {
    index: u32,
    data: Vec<u8>,
    origin: Option<ObservedFileOrigin>,
}

impl CapturedPart {
    pub(crate) const fn new(index: u32, data: Vec<u8>) -> Self {
        Self {
            index,
            data,
            origin: None,
        }
    }

    pub(crate) const fn index(&self) -> u32 {
        self.index
    }

    pub(crate) fn data(&self) -> &[u8] {
        &self.data
    }

    pub(crate) fn into_data(self) -> Vec<u8> {
        self.data
    }
}

/// The parts of a texture, keeping a copy of one part's data as it is read.
pub(crate) struct Capturing<'p, 'a> {
    pub(crate) parts: &'p Parts<'a>,
    pub(crate) capture: Option<RefCell<CapturedPart>>,
    pub(crate) file_reads: Option<&'p RefCell<FilePartReads>>,
}

impl SiblingReader for Capturing<'_, '_> {
    type Part<'r>
        = CapturingReader<'r>
    where
        Self: 'r;

    fn part_len(&self, index: u32) -> io::Result<Option<u64>> {
        self.parts.part_len(index)
    }

    fn can_stream_surfaces(&self) -> bool {
        self.file_reads.is_none() && self.parts.can_stream_surfaces()
    }

    fn open_part(&self, index: u32) -> io::Result<Self::Part<'_>> {
        let sink = self
            .capture
            .as_ref()
            .and_then(|capture| capture.try_borrow_mut().ok())
            .filter(|capture| capture.index == index)
            .map(|mut data| {
                data.data.clear();
                data.origin = None;
                data
            });
        Ok(CapturingReader {
            inner: self.parts.open_part(index)?,
            sink,
            index,
            file_reads: self.file_reads,
        })
    }
}

/// The data of one part, appended to the captured data when it is the captured part.
pub(crate) struct CapturingReader<'r> {
    inner: PartReader<'r>,
    sink: Option<RefMut<'r, CapturedPart>>,
    index: u32,
    file_reads: Option<&'r RefCell<FilePartReads>>,
}

impl Read for CapturingReader<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.inner.read(buffer)?;
        if let Some(sink) = &mut self.sink {
            sink.data
                .extend_from_slice(buffer.get(..count).unwrap_or_default());
        }
        Ok(count)
    }
}

impl Drop for CapturingReader<'_> {
    fn drop(&mut self) {
        let origin = self.inner.file_origin();
        if let Some(sink) = &mut self.sink {
            sink.origin.clone_from(&origin);
        }
        if let Some(reads) = self.file_reads {
            reads.borrow_mut().record(self.index, origin);
        }
    }
}

/// The parts of a texture with one part served from data captured earlier instead of read again.
pub(crate) struct Replay<'p, 'a> {
    pub(crate) parts: &'p Parts<'a>,
    pub(crate) captured: Option<&'p CapturedPart>,
    pub(crate) file_read: Option<&'p RefCell<Option<ObservedFileOrigin>>>,
}

impl SiblingReader for Replay<'_, '_> {
    type Part<'r>
        = ReplayReader<'r>
    where
        Self: 'r;

    fn part_len(&self, index: u32) -> io::Result<Option<u64>> {
        match self.captured {
            Some(captured) if captured.index == index => Ok(Some(captured.data.len() as u64)),
            _ => self.parts.part_len(index),
        }
    }

    fn open_part(&self, index: u32) -> io::Result<Self::Part<'_>> {
        let inner = match self.captured {
            Some(captured) if captured.index == index => ReplayInput::Captured {
                data: &captured.data,
                origin: captured.origin.as_ref(),
            },
            _ => ReplayInput::Part(self.parts.open_part(index)?),
        };
        Ok(ReplayReader {
            inner,
            observed: self.file_read,
        })
    }
}

/// The data of one part: captured earlier or read from where it is stored.
pub(crate) struct ReplayReader<'r> {
    inner: ReplayInput<'r>,
    observed: Option<&'r RefCell<Option<ObservedFileOrigin>>>,
}

enum ReplayInput<'r> {
    Captured {
        data: &'r [u8],
        origin: Option<&'r ObservedFileOrigin>,
    },
    Part(PartReader<'r>),
}

impl Read for ReplayReader<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match &mut self.inner {
            ReplayInput::Captured { data, .. } => data.read(buffer),
            ReplayInput::Part(reader) => reader.read(buffer),
        }
    }
}

impl Drop for ReplayReader<'_> {
    fn drop(&mut self) {
        if let Some(observed) = self.observed {
            *observed.borrow_mut() = match &self.inner {
                ReplayInput::Captured { origin, .. } => origin.cloned(),
                ReplayInput::Part(reader) => reader.file_origin(),
            };
        }
    }
}
