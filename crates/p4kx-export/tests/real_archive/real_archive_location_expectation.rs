// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;

use serde::Serialize;

use super::TestResult;

#[derive(Serialize)]
pub(super) enum ExpectedLocations {
    Positive,
    Empty(BTreeMap<u32, usize>),
}

impl ExpectedLocations {
    pub(super) fn configured_empty() -> TestResult<Self> {
        let input = std::env::var("P4KX_LOCATION_ROOT_MISSING")?;
        let pairs = serde_json::from_str::<Vec<(u32, usize)>>(&input)?;
        Ok(Self::Empty(root_counts(pairs)?))
    }

    pub(super) fn require_roots(
        &self,
        observed: impl IntoIterator<Item = (u32, usize)>,
    ) -> TestResult {
        if let Self::Empty(expected) = self {
            let actual = root_counts(observed)?;
            if *expected != actual {
                return Err(format!(
                    "verified missing occurrences by root differ: expected {expected:?}, got {actual:?}"
                ).into());
            }
        }
        Ok(())
    }

    pub(super) const fn matches(&self, rows: usize) -> bool {
        match self {
            Self::Positive => rows > 0,
            Self::Empty(_) => rows == 0,
        }
    }
}

fn root_counts(pairs: impl IntoIterator<Item = (u32, usize)>) -> TestResult<BTreeMap<u32, usize>> {
    let mut counts = BTreeMap::new();
    for (root, count) in pairs {
        if counts.insert(root, count).is_some() {
            return Err(format!("duplicate physical root {root}").into());
        }
    }
    if counts.is_empty() {
        return Err("missing physical roots".into());
    }
    Ok(counts)
}

pub(super) fn require_empty_and_witnesses(
    rows: &[usize],
    source_uses: usize,
    physical_sources: usize,
) -> TestResult {
    let [locations, witnesses @ ..] = rows else {
        return Err("missing location table".into());
    };
    if *locations != 0
        || witnesses.is_empty()
        || witnesses.contains(&0)
        || source_uses == 0
        || physical_sources == 0
    {
        return Err("expected exactly zero locations and positive source-backed witnesses".into());
    }
    Ok(())
}

#[test]
fn positive_and_empty_location_requirements_are_disjoint() {
    let empty = ExpectedLocations::Empty(BTreeMap::from([(7, 0)]));
    for n in [0, 1, 5] {
        assert_eq!(
            ExpectedLocations::Positive.matches(n),
            n > 0,
            "positive case, {n} rows"
        );
        assert_eq!(empty.matches(n), n == 0, "empty case, {n} rows");
    }
}

#[test]
fn missing_counts_bind_each_physical_root_including_zero() -> TestResult {
    assert!(root_counts([]).is_err(), "missing root inventory");
    assert!(
        root_counts([(7, 1), (7, 1)]).is_err(),
        "duplicate expected root"
    );
    let expected = ExpectedLocations::Empty(root_counts([(7, 3), (8, 0)])?);
    expected.require_roots([(8, 0), (7, 3)])?;
    assert!(
        expected.require_roots([(7, 0), (8, 3)]).is_err(),
        "swapped counts"
    );
    assert!(
        expected.require_roots([(7, 3)]).is_err(),
        "omitted zero root"
    );
    assert!(
        expected.require_roots([(7, 3), (8, 0), (9, 0)]).is_err(),
        "unexpected root"
    );
    assert!(
        expected.require_roots([(7, 3), (8, 0), (8, 0)]).is_err(),
        "duplicate observed root"
    );
    Ok(())
}

#[test]
fn empty_locations_still_need_all_witnesses_and_sources() -> TestResult {
    require_empty_and_witnesses(&[0, 2], 1, 1)?;
    require_empty_and_witnesses(&[0, 1, 1], 3, 2)?;
    for rows in [&[][..], &[0], &[1, 1], &[0, 0], &[0, 1, 0], &[0, 0, 1]] {
        assert!(
            require_empty_and_witnesses(rows, 1, 1).is_err(),
            "invalid row counts {rows:?}"
        );
    }
    assert!(
        require_empty_and_witnesses(&[0, 1], 0, 1).is_err(),
        "missing source uses"
    );
    assert!(
        require_empty_and_witnesses(&[0, 1], 1, 0).is_err(),
        "missing physical sources"
    );
    Ok(())
}
