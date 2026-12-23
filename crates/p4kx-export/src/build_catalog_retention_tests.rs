// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;
use std::time::UNIX_EPOCH;

use p4kx_extraction::{Archive, DataForgeEntry, SourceUses};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestRecord, TestStruct, TestType,
    TestValue,
};
use rayon::ThreadPoolBuilder;

use super::super::write_catalog_from_with_run;
use super::support::TestResult;
use crate::export_field_inspection::FieldInspection;
use crate::options::{CatalogRetention, CatalogRun, CatalogStage};
use crate::variants::observation::{Observer, Survey};
use crate::{CatalogOptions, CatalogSummary, Compression};

const RETENTION_STAGES: &[CatalogStage] = &[
    CatalogStage::Records,
    CatalogStage::Projections,
    CatalogStage::ProjectShipVariants,
    CatalogStage::ProjectItemVariants,
    CatalogStage::ProjectLocations,
    CatalogStage::ProjectMissionBrokerEntries,
    CatalogStage::ProjectMissionLocationTemplates,
    CatalogStage::ProjectContractGenerators,
    CatalogStage::ProjectParticleLibraries,
    CatalogStage::ProjectFlareLibraries,
    CatalogStage::ProjectSubsumptionEvents,
    CatalogStage::FinalizeProjections,
    CatalogStage::ExportHealth,
];

#[test]
fn retention_witness_preserves_the_compressed_catalog_and_phase_sequence() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = fixture(folder.path(), manufacturer(), 0)?;
    let two = compare_surveys(&archive, &CatalogOptions::new(UNIX_EPOCH))?;
    check_retention(&two.retained)
}

fn compare_surveys(archive: &Archive, options: &CatalogOptions<'_>) -> TestResult<Capture> {
    let entry = DataForgeEntry::read(archive)?;
    let one = capture(archive, &entry, options, 1)?;
    let two = capture(archive, &entry, options, 2)?;
    assert_eq!(
        one.output, two.output,
        "the complete compressed wire output and references agree across thread counts"
    );
    assert_eq!(
        one.phases, two.phases,
        "the normal phase sequence agrees across thread counts"
    );

    assert_eq!(one.summary, two.summary);
    assert_eq!(one.summary.variants.ships.variants, 1);
    assert_eq!(one.summary.variants.items.variants, 1);
    for stage in [
        CatalogStage::ProjectShipVariants,
        CatalogStage::ProjectItemVariants,
        CatalogStage::ExportHealth,
    ] {
        let first = one.survey(stage)?;
        let second = two.survey(stage)?;
        assert_eq!(first.reads, second.reads);
        if stage == CatalogStage::ExportHealth {
            assert_eq!(
                first.reads.inspections, 0,
                "health consumes the captured field evidence"
            );
            assert_eq!(
                first.reads.headers, 0,
                "health does not repeat either survey"
            );
        } else {
            if stage == CatalogStage::ProjectShipVariants {
                assert_eq!(first.reads.inspections, 2);
            }
            assert!(first.reads.walks >= 2);
            assert_eq!(first.reads.headers, 5);
            assert!(first.reads.selectors > first.reads.headers);
        }
        first.report();
        second.report();
    }
    Ok(two)
}

fn check_retention(retained: &[CatalogRetention]) -> TestResult {
    assert_eq!(
        retained
            .iter()
            .map(|sample| sample.stage)
            .collect::<Vec<_>>(),
        RETENTION_STAGES,
    );
    let [before_records, after_records, ..] = retained else {
        return Err("missing Record retention measurements".into());
    };
    assert!(
        after_records.source_uses > before_records.source_uses,
        "the selected record registers proof"
    );
    assert!(
        after_records.packed_source_uses > before_records.packed_source_uses,
        "draining the record window packs unheld uses before projections"
    );
    assert!(
        after_records.field_inspections > 0,
        "the selected record leaves a field inspection"
    );
    for sample in retained {
        assert!(sample.inspection_capacity >= sample.field_inspections);
        assert_eq!(
            sample.inline_inspection_bytes,
            sample.inspection_capacity * size_of::<FieldInspection>(),
            "reserved inline bytes match the live vector's capacity"
        );
    }
    Ok(())
}

struct Capture {
    summary: CatalogSummary,
    surveys: Vec<Survey>,
    output: Vec<u8>,
    phases: Vec<CatalogStage>,
    retained: Vec<CatalogRetention>,
}

impl Capture {
    fn survey(&self, stage: CatalogStage) -> TestResult<&Survey> {
        self.surveys
            .iter()
            .find(|survey| survey.stage == stage)
            .ok_or_else(|| "missing survey".into())
    }
}

fn capture(
    archive: &Archive,
    entry: &DataForgeEntry,
    options: &CatalogOptions<'_>,
    threads: usize,
) -> TestResult<Capture> {
    let pool = ThreadPoolBuilder::new().num_threads(threads).build()?;
    let captured = pool.install(|| {
        let phases = RefCell::new(Vec::new());
        let surveys = RefCell::new(Vec::new());
        let observer = Observer::default();
        let phase_report = |stage| {
            if let Some(previous) = observer.phase(stage) {
                surveys.borrow_mut().push(previous);
            }
            phases.borrow_mut().push(stage);
        };
        let retained = RefCell::new(Vec::new());
        let retention_report = |sample, _: &SourceUses| {
            retained.borrow_mut().push(sample);
            Ok(())
        };
        let run = CatalogRun::new(options, Some(&phase_report)).with_retention(&retention_report);
        let (summary, output) =
            write_catalog_from_with_run(archive, entry, run, Compression::ZSTD, || Ok(Vec::new()))
                .map_err(|error| error.to_string())?;
        Ok::<_, String>(Capture {
            summary,
            surveys: surveys.into_inner(),
            output,
            phases: phases.into_inner(),
            retained: retained.into_inner(),
        })
    })?;
    Ok(captured)
}

#[test]
fn variant_surveys_preserve_physical_failures_in_diagnostic_output() -> TestResult {
    let folder = tempfile::tempdir()?;
    let archive = fixture(folder.path(), manufacturer().declared_size(5), 0)?;
    let options = CatalogOptions {
        publication_mode: crate::CatalogPublicationMode::DiagnosticPartial,
        ..CatalogOptions::new(UNIX_EPOCH)
    };
    let result = compare_surveys(&archive, &options)?;
    assert_eq!(result.summary.export_health().failed_records().len(), 1);
    Ok(())
}

#[test]
#[ignore = "synthetic catalog timing: run alone with --ignored and --nocapture"]
fn synthetic_catalog_variant_timing() -> TestResult {
    use std::hash::{DefaultHasher, Hash as _, Hasher as _};
    use std::io::{self, Write as _};
    use std::time::{Duration, Instant};

    const UNRELATED: u128 = 32_768;
    const PASSES: usize = 7;

    let folder = tempfile::tempdir()?;
    let archive = fixture(folder.path(), manufacturer(), UNRELATED)?;
    let entry = DataForgeEntry::read(&archive)?;
    let options = CatalogOptions::new(UNIX_EPOCH);
    let mut digest = DefaultHasher::new();
    let mut elapsed = Duration::ZERO;
    for round in 0..=PASSES {
        let start = Instant::now();
        let (summary, output) = crate::write_catalog_from(
            &archive,
            &entry,
            options.with_full_provenance(),
            Compression::ZSTD,
            || Ok(Vec::new()),
        )?;
        if round > 0 {
            elapsed += start.elapsed();
        }
        assert_eq!(summary.variants.ships.variants, 1);
        assert_eq!(summary.variants.items.variants, 1);
        output.hash(&mut digest);
    }
    writeln!(
        io::stderr().lock(),
        "catalog passes={PASSES} elapsed_us={} digest={}",
        elapsed.as_micros(),
        digest.finish()
    )?;
    Ok(())
}

fn manufacturer() -> TestStruct {
    TestStruct::new("SCItemManufacturer").field("Code", TestType::String)
}

fn fixture(folder: &std::path::Path, schema: TestStruct, unrelated: u128) -> TestResult<Archive> {
    let vehicle = "scripts/entities/vehicles/implementations/xml/fixture.xml";
    let ship = |guid, name| {
        TestEntity::new(
            guid,
            name,
            format!("libs/foundry/records/entities/spaceships/{name}.xml"),
        )
        .vehicle(vehicle, "")
        .record()
    };
    let item = |guid, name| {
        TestEntity::new(
            guid,
            name,
            format!("libs/foundry/records/entities/scitem/fixture/{name}.xml"),
        )
        .attach_type("PowerPlant")
        .physics_mass(2.0)
        .record()
    };
    let mut builder = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .record(ship(2, "Fixture_Alpha"))
        .record(ship(3, "Fixture_Alpha_Blue"))
        .record(item(4, "Fixture_Item"))
        .record(item(5, "Fixture_Item_Blue"))
        .structure(schema)
        .record(
            TestRecord::new(
                1,
                "SCItemManufacturer",
                "SCItemManufacturer.Fixture",
                "libs/foundry/records/scitemmanufacturer/fixture.xml",
            )
            .value("Code", TestValue::text("FIXTURE")),
        )
        .structure(TestStruct::new("Unrelated").field("Code", TestType::String));
    for index in 0..unrelated {
        builder = builder.record(
            TestRecord::new(
                index + 20,
                "Unrelated",
                format!("Unrelated.{index}"),
                format!("libs/foundry/records/unrelated/{index}.xml"),
            )
            .value("Code", TestValue::text("outside")),
        );
    }
    let database = builder.build();
    let path = folder.join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", database))
        .entry(TestEntry::stored(
            format!("Data/{vehicle}"),
            b"<Vehicle/>".to_vec(),
        ))
        .write_to(&path)?;
    Ok(Archive::open(path)?)
}
