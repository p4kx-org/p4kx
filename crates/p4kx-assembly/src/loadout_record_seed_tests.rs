// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::num::NonZeroUsize;

use p4kx_dataforge::DataForge;
use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct, TestType, TestValue};

use super::LoadoutRecordCache;
use crate::resolver_observation::alias_fixture;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn seeding_keeps_original_trees_without_evicting_at_either_limit() -> TestResult {
    let bytes = alias_fixture::database();
    let forge = DataForge::open(&bytes)?;
    let first = forge.record(0).ok_or("first physical alias")?;
    let second = forge.record(1).ok_or("second physical alias")?;
    let first_bytes = super::retained_bytes(&first.tree()?).ok_or("readable first alias")?;
    let second_bytes = super::retained_bytes(&second.tree()?).ok_or("readable second alias")?;
    let two = NonZeroUsize::new(2).ok_or("two entry slots")?;
    let limits = [
        (NonZeroUsize::MIN, usize::MAX, false),
        (two, first_bytes, false),
        (two, first_bytes + second_bytes - 1, true),
    ];
    for (entries, bytes, spare_after_first) in limits {
        let mut cache = LoadoutRecordCache::new(&forge, entries, bytes);
        let tree = first.tree()?;
        let original_fields = tree.fields().as_ptr();
        assert!(
            cache.try_seed(tree),
            "the first admitted original tree fits"
        );
        assert_eq!(
            cache.has_seed_capacity(),
            spare_after_first,
            "an exact fit stops offers immediately at either limit"
        );
        assert!(
            !cache.try_seed(second.tree()?),
            "seeding never evicts existing trees"
        );
        assert!(
            !cache.has_seed_capacity(),
            "refusal stops seeding even when one byte is missing"
        );
        let seeds = cache.entries.get_mut().map_err(|_| "seeded cache")?;
        let retained = seeds
            .get(first.index())
            .ok_or("first admitted original tree")?;
        assert!(
            std::ptr::eq(retained.fields().as_ptr(), original_fields),
            "seeding retains the already decoded allocation from the original owner"
        );
        assert!(
            seeds.get(second.index()).is_none(),
            "seeding never evicts the earlier tree"
        );
    }
    Ok(())
}

#[test]
fn foreign_and_duplicate_seeds_leave_room_for_other_owners() -> TestResult {
    let bytes = alias_fixture::database();
    let forge = DataForge::open(&bytes)?;
    let foreign = DataForge::open(&bytes)?;
    let first = forge.record(0).ok_or("first physical alias")?;
    let second = forge.record(1).ok_or("second physical alias")?;
    let foreign_first = foreign.record(0).ok_or("foreign physical alias")?;
    let two = NonZeroUsize::new(2).ok_or("two entry slots")?;
    let mut cache = LoadoutRecordCache::new(&forge, two, usize::MAX);
    assert!(
        !cache.try_seed(foreign_first.tree()?),
        "a foreign tree cannot enter the cache"
    );
    assert!(cache.has_seed_capacity(), "a rejected source leaves room");
    assert!(cache.try_seed(first.tree()?), "first owner fits");
    assert!(
        !cache.try_seed(first.tree()?),
        "the physical owner is already present"
    );
    assert!(cache.has_seed_capacity(), "a duplicate leaves room");
    assert!(cache.try_seed(second.tree()?), "the other owner fits");
    assert!(!cache.has_seed_capacity(), "both slots are occupied");
    Ok(())
}

#[test]
fn exact_byte_fill_allows_new_seeds_after_a_smaller_read() -> TestResult {
    use super::LoadoutRecordReader;

    let bytes = DataForgeBuilder::new()
        .structure(TestStruct::new("Owner").array("flags", TestType::Bool))
        .record(
            TestRecord::new(1, "Owner", "Owner.Large", "fixture/large.xml")
                .value("flags", TestValue::Array(vec![TestValue::Bool(true); 32])),
        )
        .record(TestRecord::new(
            2,
            "Owner",
            "Owner.Read",
            "fixture/read.xml",
        ))
        .record(TestRecord::new(
            3,
            "Owner",
            "Owner.Seed",
            "fixture/seed.xml",
        ))
        .build();
    let forge = DataForge::open(&bytes)?;
    let large = forge.record(0).ok_or("large seed")?.tree()?;
    let read = forge.record(1).ok_or("smaller read")?;
    let next = forge.record(2).ok_or("smaller seed")?;
    let budget = super::retained_bytes(&large).ok_or("readable large seed")?;
    let mut cache = LoadoutRecordCache::new(&forge, NonZeroUsize::MAX, budget);
    assert!(cache.try_seed(large), "the first seed exactly fits");
    assert!(
        !cache.has_seed_capacity(),
        "no bytes remain for another seed"
    );
    cache
        .read(&read)?
        .ok_or("the smaller read evicts the initial seed")?;
    assert!(
        cache.has_seed_capacity(),
        "the read made space without a seed refusal"
    );
    assert!(
        cache.try_seed(next.tree()?),
        "seeding resumes within the byte limit"
    );
    Ok(())
}
