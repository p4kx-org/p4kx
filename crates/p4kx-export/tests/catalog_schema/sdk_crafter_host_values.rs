// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::super::record_values;
use super::{
    ALIAS_HOST, BROKEN_SHIP, CatalogLanguageSelection, CatalogQuerySession, EMPTY_SHIP, HOST,
    MOUNTED, OTHER_HOST, TestResult,
};

#[test]
fn station_values_preserve_physical_host_selection_and_distinct_nested_positions() -> TestResult<()>
{
    use p4kx_export::CatalogError;
    use p4kx_extraction::{CancelToken, EvidenceStatus};

    let (_directory, archive) = super::open()?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    for index in [
        HOST,
        OTHER_HOST,
        u32::try_from(ALIAS_HOST)?,
        EMPTY_SHIP,
        BROKEN_SHIP,
        MOUNTED,
        u32::MAX,
    ] {
        let checked = parsed.read_crafter_hosts(index, None)?;
        let values = parsed.values_only().read_crafter_hosts(index, None)?;
        assert!(
            matches!(values.evidence, EvidenceStatus::Unassessed),
            "no dependency proof"
        );
        assert_eq!(
            values.host_state, checked.host_state,
            "host state for Record {index}"
        );
        record_values::check_availability(checked.availability, values.availability)?;
        record_values::check_selection(&checked.loadout_coverage, &values.loadout_selection);
        record_values::check_selection(&checked.crafter_coverage, &values.crafter_selection);
        crate::sdk_marker_values::check(&checked.rows, &values.rows)?;
    }
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(
        matches!(
            parsed.values_only().read_crafter_hosts(HOST, Some(&cancel)),
            Err(CatalogError::Cancelled)
        ),
        "cancellation precedes host resolution"
    );
    Ok(())
}
