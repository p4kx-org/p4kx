// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{CancelToken, DataForge, Filter, RecordTree};

use super::projectile_ammo_read;
use super::weapon_rows::DependencyReport;
use super::{AmmoBinding, AmmoContainer, WeaponMagazineOutcome, WeaponMagazineResolution};
use crate::catalog_projection::CatalogProjection;
use crate::catalog_queries::CatalogRecordCoverage;
use crate::catalog_read::scoped_source_read::ScopedSourceRead;
use crate::catalog_v3::ammo_definition::{AmmoDefinition, PreparedAmmoDefinition};
use crate::catalog_v3::catalog_item_components::{self, resolution::MagazineDependencies};
use crate::export_ledger::ExportLedger;
use crate::record_observation::RecordObservation;
use crate::{CatalogError, Kind};

/// The two canonical rows of an admitted off-owner magazine container.
#[derive(Debug)]
#[non_exhaustive]
pub struct LinkedMagazineSources<'source> {
    /// The authored container configuration.
    pub container: AmmoContainer<'source>,
    /// The authored ammunition slot binding of the same physical component.
    pub binding: AmmoBinding<'source>,
}

/// The observed primary resolution and out-of-selection magazine rows of one weapon.
#[derive(Debug)]
#[non_exhaustive]
pub struct WeaponMagazineDependencyOwner<'source, Report = CatalogRecordCoverage> {
    /// The original weapon owner and observed primary magazine route.
    pub resolution: WeaponMagazineResolution,
    /// Admitted out-of-selection container and binding pairs in physical slot order.
    pub dependencies: Vec<LinkedMagazineSources<'source>>,
    /// The readable primary definition, including targets outside independent admission.
    pub primary_ammo_definition: Option<AmmoDefinition<'source>>,
    /// Physical selection failures for dependencies, with field coverage in checked queries.
    pub dependency_coverage: Report,
}

pub(super) fn read<'source, Report: DependencyReport>(
    forge: &'source DataForge<'source>,
    tree: &RecordTree<'source>,
    projection: &CatalogProjection<'_, 'source>,
    admission: &RecordObservation<'_, 'source>,
    cancel: Option<&CancelToken>,
    filter: Option<&Filter>,
) -> Result<ScopedSourceRead<Vec<WeaponMagazineDependencyOwner<'source, Report>>>, CatalogError> {
    let retained = MagazineDependencies::new(filter);
    let mut read = catalog_item_components::read_magazine_resolution(
        forge,
        tree,
        projection,
        admission,
        cancel,
        Some(&retained),
    )?;
    let mut ledger = ExportLedger::default();
    let dependencies = retained
        .take(&mut ledger)?
        .map(|row| LinkedMagazineSources {
            container: row.container,
            binding: row.binding,
        })
        .collect();
    let mut coverage = projectile_ammo_read::magazine_coverage(ledger)?;
    let checked = projection.original().collects_evidence();
    if let Some(primary) = &read.value {
        observe_outcome(&primary.row, &mut coverage, checked);
    }
    let primary_ammo_definition = match read.value.as_ref().and_then(|primary| primary.ammo_index) {
        Some(index) => projectile_ammo_read::read_ammo(
            forge,
            &projection.for_kind(Kind::AmmoDefinitions),
            index,
            filter,
            cancel,
            &mut coverage,
        )?
        .map(PreparedAmmoDefinition::into_definition),
        None => None,
    };
    if checked {
        coverage.incomplete_fields.sort_unstable();
        coverage.incomplete_fields.dedup();
        read.selection_complete &=
            coverage.unreadable_bodies.is_empty() && coverage.incomplete_fields.is_empty();
    }
    Ok(read.map(|route| {
        route
            .map(|primary| WeaponMagazineDependencyOwner {
                resolution: primary.row,
                dependencies,
                primary_ammo_definition,
                dependency_coverage: Report::finish(coverage),
            })
            .into_iter()
            .collect()
    }))
}

fn observe_outcome(
    row: &WeaponMagazineResolution,
    coverage: &mut CatalogRecordCoverage,
    checked: bool,
) {
    if let Some(outcome) = row.outcome().value() {
        match outcome {
            WeaponMagazineOutcome::LinkedTargetUnreadable {
                magazine_record_index,
                ..
            } => {
                coverage
                    .unreadable_bodies
                    .extend(magazine_record_index.value().copied());
            }
            WeaponMagazineOutcome::LinkedContainerUndetermined {
                magazine_record_index,
            } if checked => {
                coverage
                    .incomplete_fields
                    .extend(magazine_record_index.value().copied());
            }
            _ => {}
        }
    }
}
