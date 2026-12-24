// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::ops::Range;

use p4kx_audio::{HircKind, HircValue, MusicNode, MusicStinger, Soundbank};

use p4kx_extraction::EvidenceMode;

use super::AudioFileError;
use super::event_sources::EventDeclaration;
use super::language::bank_language;

/// A soundbank Entry of the audio index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexedSoundbank {
    path: Box<str>,
    id: u32,
    language_id: u32,
    event_count: u32,
    pub(crate) entry: usize,
    pub(super) media_data_body: Option<u64>,
    prefetched_wems: Box<[u32]>,
}

impl IndexedSoundbank {
    /// Returns the path of the soundbank Entry.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Returns the position of the soundbank Entry in the owning Archive.
    #[must_use]
    pub const fn entry_position(&self) -> usize {
        self.entry
    }

    /// Returns the file name of the soundbank Entry, e.g. `SSAM_ORIG_890J.bnk`.
    #[must_use]
    pub fn file_name(&self) -> &str {
        self.path.rsplit(['\\', '/']).next().unwrap_or_default()
    }

    /// Returns the language folder the soundbank lies in, e.g. `English(US)`, or `None` for a
    /// soundbank that is not localised.
    #[must_use]
    pub fn language(&self) -> Option<&str> {
        bank_language(&self.path)
    }

    /// Returns the soundbank ID its `BKHD` section states.
    #[must_use]
    pub const fn id(&self) -> u32 {
        self.id
    }

    /// Returns the language ID its `BKHD` section states.
    #[must_use]
    pub const fn language_id(&self) -> u32 {
        self.language_id
    }

    /// Returns how many Event objects its `HIRC` section holds.
    #[must_use]
    pub const fn event_count(&self) -> u32 {
        self.event_count
    }

    pub(super) fn has_prefetched_wem(&self, id: u32) -> bool {
        self.prefetched_wems.binary_search(&id).is_ok()
    }
}

/// A WEM a soundbank embeds: its ID, its offset in the `DATA` section and its length.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EmbeddedMedia {
    pub(crate) id: u32,
    pub(crate) offset: u64,
    pub(crate) len: u64,
    pub(crate) triplet_offset: u64,
}

#[derive(Debug)]
pub(super) enum BankEvents {
    Values(Vec<u32>),
    Checked {
        declarations: Vec<EventDeclaration>,
        version: Option<Range<usize>>,
    },
}

impl BankEvents {
    fn read(bank: &Soundbank<&[u8]>, mode: EvidenceMode) -> Self {
        let events = bank
            .objects()
            .iter()
            .enumerate()
            .filter(|(_, object)| object.kind == HircKind::Event);
        match mode {
            EvidenceMode::ValuesOnly => Self::Values(events.map(|(_, object)| object.id).collect()),
            EvidenceMode::Checked => Self::Checked {
                declarations: events
                    .map(|(ordinal, object)| EventDeclaration::of(ordinal, object))
                    .collect(),
                version: bank.version_byte_range(),
            },
        }
    }

    const fn len(&self) -> usize {
        match self {
            Self::Values(ids) => ids.len(),
            Self::Checked { declarations, .. } => declarations.len(),
        }
    }
}

/// What the audio index keeps of one soundbank.
#[derive(Debug)]
pub(crate) struct BankContents {
    pub(crate) soundbank: IndexedSoundbank,
    pub(super) events: BankEvents,
    pub(crate) media: Vec<EmbeddedMedia>,
    pub(crate) stingers: Vec<BankStinger>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct BankStinger {
    pub(crate) ids: MusicStinger,
    pub(crate) scheduled_at: Option<StingerDeclaration>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct StingerDeclaration {
    pub(super) object: usize,
    pub(super) row: usize,
}

pub(super) const fn music_node(value: &HircValue) -> Option<&MusicNode> {
    match value {
        HircValue::MusicSegment(segment) => Some(&segment.node),
        HircValue::MusicSwitch(switch) => Some(&switch.node),
        HircValue::MusicPlaylist(playlist) => Some(&playlist.node),
        _ => None,
    }
}

/// Parses the soundbank at the Archive position `entry` and returns it with the IDs of its Event
/// objects and the WEMs it embeds.
pub(crate) fn read(
    path: &str,
    entry: usize,
    bytes: &[u8],
    mode: EvidenceMode,
) -> Result<BankContents, AudioFileError> {
    let bank = Soundbank::parse(bytes)?;
    let events = BankEvents::read(&bank, mode);
    let mut wems = bank.wems().peekable();
    let media_data_body = wems.peek().map(|wem| wem.source().data_body_offset());
    let mut prefetched_wems = Vec::new();
    let media = wems
        .map(|wem| {
            if wem.is_prefetch() {
                prefetched_wems.push(wem.id());
            }
            EmbeddedMedia {
                id: wem.id(),
                offset: wem.offset(),
                len: u64::try_from(wem.bytes().len()).unwrap_or(u64::MAX),
                triplet_offset: wem.source().triplet_offset(),
            }
        })
        .collect();
    let stingers = bank
        .objects()
        .iter()
        .enumerate()
        .filter_map(|(ordinal, object)| Some((ordinal, music_node(&object.value)?)))
        .flat_map(|(object, node)| {
            node.stingers
                .iter()
                .copied()
                .enumerate()
                .filter(|(_, ids)| ids.segment_id != 0)
                .map(move |(row, ids)| BankStinger {
                    ids,
                    scheduled_at: node
                        .stinger_scheduling_evidence(row)
                        .map(|_| StingerDeclaration { object, row }),
                })
        })
        .collect();
    let header = bank.header();
    Ok(BankContents {
        soundbank: IndexedSoundbank {
            path: path.into(),
            id: header.id,
            language_id: header.language_id,
            event_count: u32::try_from(events.len()).unwrap_or(u32::MAX),
            entry,
            media_data_body,
            prefetched_wems: prefetched_wems.into_boxed_slice(),
        },
        events,
        media,
        stingers,
    })
}

#[cfg(test)]
mod tests {
    use p4kx_extraction::EvidenceMode;
    use p4kx_testkit::{TestBank, TestHircObject};

    use super::{BankEvents, read};

    #[test]
    fn plain_events_hold_only_ids_in_object_order() -> Result<(), Box<dyn std::error::Error>> {
        let bytes = TestBank::new(1)
            .object(TestHircObject::event(9, &[1]))
            .object(TestHircObject::event(7, &[2]))
            .object(TestHircObject::event(9, &[3]))
            .bytes();
        let bank = read("test.bnk", 0, &bytes, EvidenceMode::ValuesOnly)?;
        let BankEvents::Values(ids) = bank.events else {
            return Err("unexpected physical event declarations".into());
        };
        assert_eq!(ids, [9, 7, 9], "object order and duplicates");
        Ok(())
    }
}
