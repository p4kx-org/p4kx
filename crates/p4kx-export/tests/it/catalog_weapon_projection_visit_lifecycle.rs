// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_export::CatalogError;
use p4kx_export::catalog_queries::equipment::{self, EquipmentVisitSummary};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, ParsedCatalogQueries,
};
use p4kx_extraction::{CancelToken, DataForgeEntry};

use super::{ALIAS, EMPTY, UNREADABLE, WEAPON, check_summary, database};
use crate::commodity_v3_fixture::{self as common, DcbOrigin, TestResult};

#[derive(Clone, Copy)]
enum Projection {
    Projectile,
    Combat,
}

#[test]
fn projection_visitors_stop_on_failure_or_cancellation_and_allow_reuse() -> TestResult {
    let (_folder, archive) = common::open(&database(), DcbOrigin::Plain)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let parsed = session.parsed(None)?;
    for projection in [Projection::Projectile, Projection::Combat] {
        check_stop(&parsed, projection)?;
    }
    Ok(())
}

fn check_stop(parsed: &ParsedCatalogQueries<'_>, projection: Projection) -> TestResult {
    let mut seen = Vec::new();
    let failed = visit(parsed, projection, None, |index| -> TestResult {
        seen.push(index);
        Err("the consumer stopped".into())
    });
    assert_eq!(
        seen,
        [WEAPON],
        "a visitor failure stops before the next owner"
    );
    assert_eq!(
        failed.err().map(|error| error.to_string()).as_deref(),
        Some("the consumer stopped"),
        "the visitor returns the consumer error"
    );

    let cancel = CancelToken::new();
    seen.clear();
    let cancelled = visit(
        parsed,
        projection,
        Some(&cancel),
        |index| -> Result<(), CatalogError> {
            seen.push(index);
            cancel.cancel();
            Ok(())
        },
    );
    assert_eq!(seen, [WEAPON], "cancellation stops before the next owner");
    assert!(
        matches!(cancelled, Err(CatalogError::Cancelled)),
        "the visitor returns cancellation"
    );

    seen.clear();
    let summary = visit(parsed, projection, None, |index| -> TestResult {
        seen.push(index);
        Ok(())
    })?;
    check_summary(&summary, &seen, &[WEAPON, ALIAS, EMPTY], &[UNREADABLE]);
    Ok(())
}

fn visit<E: From<CatalogError>>(
    parsed: &ParsedCatalogQueries<'_>,
    projection: Projection,
    cancel: Option<&CancelToken>,
    mut inspect: impl FnMut(u32) -> Result<(), E>,
) -> Result<EquipmentVisitSummary, E> {
    match projection {
        Projection::Projectile => {
            parsed.visit_projectile_ammo(CatalogRecordSelection::All, cancel, |index, _| {
                inspect(index)
            })
        }
        Projection::Combat => {
            parsed.visit_weapon_combat_bases(CatalogRecordSelection::All, cancel, |index, _| {
                inspect(index)
            })
        }
    }
}

#[test]
fn archive_and_decoded_entry_projection_visitors_keep_the_selected_physical_owner() -> TestResult {
    let (_folder, archive) = common::open(&database(), DcbOrigin::Plain)?;
    let entry = DataForgeEntry::read(&archive)?;
    let selection = CatalogRecordSelection::RecordIndex(ALIAS);
    let mut seen = Vec::new();
    let projectile =
        equipment::visit_projectile_ammo(&archive, selection, None, |index, _| -> TestResult {
            seen.push(index);
            Ok(())
        })?;
    check_summary(&projectile, &seen, &[ALIAS], &[]);
    seen.clear();
    let projectile_from = equipment::visit_projectile_ammo_from(
        &archive,
        &entry,
        selection,
        None,
        |index, _| -> TestResult {
            seen.push(index);
            Ok(())
        },
    )?;
    check_summary(&projectile_from, &seen, &[ALIAS], &[]);
    seen.clear();
    let combat = equipment::visit_weapon_combat_bases(
        &archive,
        selection,
        None,
        |index, _| -> TestResult {
            seen.push(index);
            Ok(())
        },
    )?;
    check_summary(&combat, &seen, &[ALIAS], &[]);
    seen.clear();
    let combat_from = equipment::visit_weapon_combat_bases_from(
        &archive,
        &entry,
        selection,
        None,
        |index, _| -> TestResult {
            seen.push(index);
            Ok(())
        },
    )?;
    check_summary(&combat_from, &seen, &[ALIAS], &[]);
    Ok(())
}
