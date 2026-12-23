// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{CancelToken, DataForge, Guid};

use crate::CatalogError;
use crate::catalog_query_session::checkpoint;
#[cfg(any(test, feature = "verification"))]
use crate::contract_guid_trace as trace;

#[derive(Clone, Copy)]
pub(crate) enum Operation {
    Count,
    Position,
    Publish,
    Place,
}

pub(crate) struct GuidIndex<'source> {
    pub(crate) forge: &'source DataForge<'source>,
    rows: BTreeMap<Guid, Vec<u32>>,
    #[cfg(any(test, feature = "verification"))]
    direct: bool,
}

impl<'source> GuidIndex<'source> {
    pub(crate) fn new(
        forge: &'source DataForge<'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<Self, CatalogError> {
        Self::build(forge, cancel, || {})
    }

    fn build(
        forge: &'source DataForge<'source>,
        cancel: Option<&CancelToken>,
        mut inserted: impl FnMut(),
    ) -> Result<Self, CatalogError> {
        #[cfg(any(test, feature = "verification"))]
        let started = std::time::Instant::now();
        #[cfg(any(test, feature = "verification"))]
        if trace::direct() {
            checkpoint(cancel)?;
            let indexed = forge.records_by_guid_if_indexed(Guid::default()).is_some();
            let _first = forge.records_by_guid(Guid::default()).next();
            checkpoint(cancel)?;
            trace::built(
                started.elapsed(),
                forge.record_count() * size_of::<u32>(),
                indexed,
            );
            return Ok(Self {
                forge,
                rows: BTreeMap::new(),
                direct: true,
            });
        }
        let mut rows: BTreeMap<Guid, Vec<u32>> = BTreeMap::new();
        for record in forge.records() {
            checkpoint(cancel)?;
            rows.entry(record.guid()).or_default().push(record.index());
            inserted();
        }
        #[cfg(any(test, feature = "verification"))]
        trace::built(
            started.elapsed(),
            rows.values()
                .map(|values| size_of::<(Guid, Vec<u32>)>() + values.capacity() * size_of::<u32>())
                .sum(),
            false,
        );
        Ok(Self {
            forge,
            rows,
            #[cfg(any(test, feature = "verification"))]
            direct: false,
        })
    }

    /// Looks up the physical candidates for name publication.
    pub(crate) fn get(&self, guid: &Guid) -> Option<Positions<'_>> {
        let positions = self.lookup(Operation::Publish, *guid);
        (!positions.as_slice().is_empty()).then_some(positions)
    }

    pub(crate) fn lookup(&self, operation: Operation, guid: Guid) -> Positions<'_> {
        #[cfg(any(test, feature = "verification"))]
        let started = std::time::Instant::now();
        let positions = self.read(guid);
        #[cfg(any(test, feature = "verification"))]
        trace::lookup(
            operation,
            started.elapsed(),
            positions.as_slice().is_empty(),
        );
        #[cfg(not(any(test, feature = "verification")))]
        let _ = operation;
        positions
    }

    fn read(&self, guid: Guid) -> Positions<'_> {
        #[cfg(any(test, feature = "verification"))]
        if self.direct {
            let mut records = self
                .forge
                .records_by_guid(guid)
                .map(|record| record.index());
            let Some(first) = records.next() else {
                return Positions::Borrowed(&[]);
            };
            let Some(second) = records.next() else {
                return Positions::Single(first);
            };
            let mut positions = vec![first, second];
            positions.extend(records);
            return Positions::Multiple(positions);
        }
        Positions::Borrowed(self.rows.get(&guid).map_or(&[], Vec::as_slice))
    }
}

pub(crate) enum Positions<'rows> {
    Borrowed(&'rows [u32]),
    #[cfg(any(test, feature = "verification"))]
    Single(u32),
    #[cfg(any(test, feature = "verification"))]
    Multiple(Vec<u32>),
}

impl Positions<'_> {
    pub(crate) const fn as_slice(&self) -> &[u32] {
        match self {
            Self::Borrowed(rows) => rows,
            #[cfg(any(test, feature = "verification"))]
            Self::Single(row) => std::slice::from_ref(row),
            #[cfg(any(test, feature = "verification"))]
            Self::Multiple(rows) => rows.as_slice(),
        }
    }

    pub(crate) fn iter(&self) -> std::slice::Iter<'_, u32> {
        self.as_slice().iter()
    }
}
#[cfg(test)]
mod tests {
    use p4kx_extraction::{CancelToken, DataForge};
    use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct};

    use super::GuidIndex;
    use crate::CatalogError;

    #[test]
    fn cancellation_after_insertion_stops_before_the_second_record()
    -> Result<(), Box<dyn std::error::Error>> {
        let bytes = DataForgeBuilder::new()
            .structure(TestStruct::new("Owner"))
            .record(TestRecord::new(1, "Owner", "Owner.First", "first.xml"))
            .record(TestRecord::new(2, "Owner", "Owner.Second", "second.xml"))
            .build();
        let forge = DataForge::open(&bytes)?;
        let cancel = CancelToken::new();
        let mut inserted = 0;
        let result = GuidIndex::build(&forge, Some(&cancel), || {
            inserted += 1;
            cancel.cancel();
        });
        assert!(
            matches!(result, Err(CatalogError::Cancelled)),
            "construction stops at the next checkpoint"
        );
        assert_eq!(inserted, 1);
        Ok(())
    }
}
