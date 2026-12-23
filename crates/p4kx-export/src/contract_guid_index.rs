// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use p4kx_extraction::{CancelToken, DataForge, Guid};

use crate::CatalogError;
use crate::catalog_query_session::checkpoint;
#[cfg(any(test, feature = "contract-index-verification"))]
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
    #[cfg(any(test, feature = "contract-index-verification"))]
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
        #[cfg(any(test, feature = "contract-index-verification"))]
        let started = std::time::Instant::now();
        #[cfg(any(test, feature = "contract-index-verification"))]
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
        #[cfg(any(test, feature = "contract-index-verification"))]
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
            #[cfg(any(test, feature = "contract-index-verification"))]
            direct: false,
        })
    }

    pub(crate) fn lookup<T>(
        &self,
        operation: Operation,
        guid: Guid,
        use_positions: impl FnOnce(&[u32]) -> T,
    ) -> T {
        #[cfg(any(test, feature = "contract-index-verification"))]
        {
            let started = std::time::Instant::now();
            let observed = |positions: &[u32]| {
                trace::lookup(operation, started.elapsed(), positions.is_empty());
                use_positions(positions)
            };
            if self.direct {
                let mut records = self
                    .forge
                    .records_by_guid(guid)
                    .map(|record| record.index());
                let Some(first) = records.next() else {
                    return observed(&[]);
                };
                let Some(second) = records.next() else {
                    return observed(&[first]);
                };
                let mut positions = vec![first, second];
                positions.extend(records);
                return observed(&positions);
            }
            observed(self.rows.get(&guid).map_or(&[], Vec::as_slice))
        }
        #[cfg(not(any(test, feature = "contract-index-verification")))]
        {
            let _ = operation;
            use_positions(self.rows.get(&guid).map_or(&[], Vec::as_slice))
        }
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
