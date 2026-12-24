// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_audio::MusicStinger;

use super::{BankStinger, StingerList};

fn stinger(trigger_id: u32, segment_id: u32) -> BankStinger {
    BankStinger {
        ids: MusicStinger {
            trigger_id,
            segment_id,
        },
        scheduled_at: None,
    }
}

#[test]
fn all_distinct_stinger_tuples_survive_multiple_banks() {
    let crafted: Vec<BankStinger> = (0..524_288).map(|number| stinger(number, 1)).collect();
    let mut list = StingerList::default();
    list.add(0, &crafted);
    list.add(1, &crafted);
    assert_eq!(
        list.seen.len(),
        2 * crafted.len(),
        "every distinct bank tuple is retained"
    );
    assert_eq!(
        list.found.len(),
        crafted.len(),
        "all original trigger identities survive"
    );
    assert!(
        list.found.values().all(|found| found.len() == 2),
        "each trigger keeps both distinct bank declarations"
    );
}

#[test]
fn a_stinger_repeated_in_one_trigger_is_kept_once() {
    let repeated = vec![stinger(7, 1); 100_000];
    let mut list = StingerList::default();
    list.add(3, &repeated);
    list.add(3, &repeated);
    list.add(4, &[stinger(7, 1)]);
    let found = list.found.get(&7).map_or(0, Vec::len);
    assert_eq!(found, 2);
}
