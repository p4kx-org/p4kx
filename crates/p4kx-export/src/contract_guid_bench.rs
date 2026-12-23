// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::Guid;
use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct, TestType, TestValue};

use super::super::ContractQueryCoverage;
use super::super::read::Retention;
use super::{CatalogTextRegistry, GeneratorFacets, Inputs, Interpreter, Projected, Transaction};
use crate::build::original_input::test_support::{self, TestResult};
use crate::contract_guid_trace::{self, Strategy};
use crate::export_ledger::ExportLedger;
use crate::mission_index::demand::{DependencyKey, PreparedOutcome};
use crate::mission_intros::Grants;
use crate::mission_places::Where;
use crate::mission_property_set::MissionPropertySets;
use crate::missions::record_read::{ContractPiece, ObservedPiece, Piece, ProjectedContracts};
use crate::spawn_pools::SpawnPools;

#[test]
fn guid_lookup_keeps_the_first_broken_candidate_before_a_valid_alias() -> TestResult {
    let place = |id, name: &str| {
        TestRecord::new(
            id,
            "StarMapObject",
            format!("StarMapObject.{name}"),
            format!("libs/foundry/records/starmap/pu/{name}.xml"),
        )
        .value("name", TestValue::text("@fixture"))
    };
    let bytes = DataForgeBuilder::new()
        .structure(TestStruct::new("StarMapObject").field("name", TestType::Locale))
        .record(place(1, "Broken").with_instance_index(u16::MAX))
        .record(place(2, "Unrelated"))
        .record(place(1, "Valid"))
        .build();
    for strategy in [Strategy::Map, Strategy::Direct] {
        let (result, counts) = contract_guid_trace::capture(strategy, || check(&bytes));
        result?;
        assert_eq!(counts.candidate_counts, 1);
        assert_eq!(counts.positions, 2);
        assert_eq!(counts.publications, 2);
        assert_eq!(counts.places, 1);
        assert_eq!(counts.misses, 1);
    }
    Ok(())
}

fn check(bytes: &[u8]) -> TestResult {
    test_support::with_projection(bytes, |forge, projection| {
        let first = forge.record(0).ok_or("broken place")?;
        let error = first.tree().expect_err("missing instance");
        let guid = first.guid();
        let key = DependencyKey::Place(guid);
        let mut interpreter =
            Interpreter::new(forge, projection, None, GeneratorFacets::Contracts)?;
        let dependencies = &mut interpreter.dependencies;
        let mut coverage = ContractQueryCoverage::default();
        let inputs = Inputs {
            original: projection.original(),
            tags: &interpreter.tags,
            places: projection,
            cancel: None,
        };
        dependencies.prepare(key, &inputs, &mut interpreter.index, &mut coverage)?;
        assert_eq!(coverage.dependencies.forward_records, [0, 2]);
        let [failure] = coverage.dependencies.forward_failures.as_slice() else {
            return Err("only the first place fails".into());
        };
        assert_eq!(failure.record().index(), 0);
        assert_eq!(failure.canonical_error(), Some(&error));
        let mut level = Where::default();
        level.locations.push(guid);
        let found = dependencies
            .places()
            .pickup(&interpreter.index, &[&level])
            .map_err(|_| "prepared place")?;
        assert_eq!(
            found.len(),
            1,
            "the later valid physical place is available"
        );
        let missing = DependencyKey::Place(Guid::default());
        dependencies
            .prepared
            .prepare(missing, PreparedOutcome::Absent)?;
        dependencies
            .prepared
            .require(missing)
            .map_err(|_| "prepared missing place")?;
        publish(&interpreter, &mut coverage)?;
        Ok(())
    })
}

fn publish<'source>(
    interpreter: &Interpreter<'_, 'source>,
    coverage: &mut ContractQueryCoverage<'source>,
) -> TestResult {
    let grants = || Grants::new(interpreter.projection.origins());
    let mut transaction = Transaction {
        retention: Retention::Summaries,
        pending: Vec::new(),
        grants: grants(),
        sets: MissionPropertySets::default(),
        pools: SpawnPools::default(),
        ledger: ExportLedger::default(),
    };
    let observed = ObservedPiece {
        definition: None,
        scenario_requirements: Vec::new(),
        local_generators: Vec::new(),
        ledger: ExportLedger::default(),
        piece: Piece::Contracts(Box::new(ContractPiece {
            projected: ProjectedContracts {
                contracts: Vec::new(),
                skipped: 0,
                grants: grants(),
                pools: SpawnPools::default(),
            },
            property_sets: MissionPropertySets::default(),
            item_rewards: Vec::new(),
        })),
    };
    let registry = CatalogTextRegistry::default();
    let staged = interpreter.projection.with_text_registry(&registry);
    interpreter.complete(
        observed,
        &staged,
        true,
        &mut transaction,
        &mut Projected::default(),
        coverage,
    )?;
    Ok(())
}
