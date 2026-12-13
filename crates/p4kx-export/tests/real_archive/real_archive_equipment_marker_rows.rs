// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use serde::Serialize;
use serde_json::{Value, json};

use super::super::OrderedRows;
use super::{Tables, TestResult};
use crate::real_archive_catalog_table_parity as parity;

#[derive(Default)]
pub(super) struct Output {
    tables: BTreeMap<&'static str, OrderedRows>,
    pub(super) counts: BTreeMap<&'static str, usize>,
}

impl Output {
    pub(super) fn append(&mut self, path: &'static str, rows: &[impl Serialize]) -> TestResult {
        for row in rows {
            self.push(path, parity::fingerprint(parity::wire_row(row)?)?)?;
        }
        Ok(())
    }

    fn push(&mut self, path: &'static str, digest: [u8; 32]) -> TestResult {
        let sequence = match self.tables.entry(path) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                let mut sequence = OrderedRows::in_wire_order();
                sequence.use_marker_projection()?;
                entry.insert(sequence)
            }
        };
        sequence.append_row(digest)
    }

    pub(super) fn finish(self, tables: &mut Tables) -> TestResult<Value> {
        if self.tables.is_empty() {
            return Err("no positive SDK rows".into());
        }
        let mut claims = BTreeMap::new();
        for (path, sequence) in self.tables {
            let hash = parity::hex_digest(sequence.sequence_digest())?;
            let rows = sequence.finish();
            claims.insert(path, json!({"rows":rows.count,"sha256":hash}));
            if tables.insert(path, rows).is_some() {
                return Err("duplicate SDK dataset".into());
            }
        }
        Ok(json!({"tables":claims,"counts":self.counts}))
    }
}

#[derive(Default)]
pub(super) struct Definitions {
    records: BTreeMap<u32, Definition>,
    last_direct: Option<u32>,
}

struct Definition {
    guid: String,
    digest: [u8; 32],
    direct: bool,
    dependency: bool,
}

impl Definitions {
    pub(super) fn retain(
        &mut self,
        index: u32,
        guid: String,
        digest: [u8; 32],
        direct: bool,
        dependency: bool,
    ) -> TestResult {
        if let Some(previous) = self.records.get(&index) {
            if direct
                || previous.guid != guid
                || previous.digest != digest
                || previous.dependency != dependency
            {
                return Err(
                    "repeated physical definition conflicts with its first observation".into(),
                );
            }
            return Ok(());
        }
        if direct == dependency {
            return Err(
                "definition lacks independent selection or has the wrong dependency state".into(),
            );
        }
        if direct {
            if let Some(last) = self.last_direct {
                let previous = self
                    .records
                    .get(&last)
                    .ok_or("missing previous definition")?;
                if (previous.guid.as_str(), last) >= (guid.as_str(), index) {
                    return Err("direct definitions are out of catalog order".into());
                }
            }
            self.last_direct = Some(index);
        }
        self.records.insert(
            index,
            Definition {
                guid,
                digest,
                direct,
                dependency,
            },
        );
        Ok(())
    }

    pub(super) fn append(self, output: &mut Output) -> TestResult {
        let mut ordered: Vec<_> = self.records.into_iter().collect();
        ordered.sort_unstable_by(|(a, left), (b, right)| left.guid.cmp(&right.guid).then(a.cmp(b)));
        let direct = ordered.iter().filter(|(_, row)| row.direct).count();
        output.counts.insert("direct", direct);
        output
            .counts
            .insert("dependencyOnly", ordered.len() - direct);
        for (_, row) in ordered {
            output.push(super::DEFINITIONS, row.digest)?;
        }
        Ok(())
    }
}
