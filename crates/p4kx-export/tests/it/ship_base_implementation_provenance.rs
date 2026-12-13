// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;
use std::time::UNIX_EPOCH;

use p4kx_assembly::{
    ArchiveFiles, LoadoutError, LoadoutFileError, LoadoutFiles, VehicleImplementation,
};
use p4kx_export::ShipBaseOptions;
use p4kx_extraction::{Archive, DataForge, DataForgeEntry, Step, Value as OriginalValue};
use p4kx_testkit::{ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry};
use rayon::ThreadPoolBuilder;
use serde_json::{Value, json};

use super::{TestResult, by_id, references};

const ADDRESS: &str = "/implementation/file";
const DIRECT_MISS: &str = "Scripts/Entities/Vehicles/Implementations/Xml/alternate/Absent.xml";
const STEM_MISS: &str = "Scripts/Entities/Vehicles/Implementations/Xml/Absent.xml";
const PRIMARY_CLASS: &str = "ACME_PathAlias";
const REUSED_CLASS: &str = "ACME_PATHALIAS";
const DIRECT_CLASS: &str = "ACME_PathDirect";
const FALLBACK_REQUEST: &str = "Scripts/Entities/Vehicles/Implementations/Xml/ACME_PathAlias.xml";
const DIRECT_REQUEST: &str = "Scripts/Entities/Vehicles/Implementations/Xml/ACME_PathDirect.xml";
const FALLBACK_ENTRY: &str =
    r"Data\scripts\entities\vehicles\implementations\xml\acme_pathalias.xml";
const DIRECT_ENTRY: &str =
    r"Data\Scripts\Entities\Vehicles\Implementations\Xml\ACME_PathDirect.xml";
const VEHICLE: &[u8] =
    br#"<Vehicle><Parts><Part name="hull" class="Animated" mass="10"/></Parts></Vehicle>"#;

#[test]
fn implementation_file_retains_fallback_and_cached_caller_in_both_formats() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    write_archive(
        &path,
        [
            TestEntry::stored(FALLBACK_ENTRY, VEHICLE).encrypted(),
            TestEntry::stored(DIRECT_ENTRY, VEHICLE),
        ],
    )?;
    let archive = Archive::open_with_key(path, Some(p4kx_testkit::test_key()))?;
    let files = ArchiveFiles::new(&archive);
    for missing in [DIRECT_MISS, STEM_MISS] {
        assert!(
            matches!(files.read(missing), Err(LoadoutFileError::NotFound)),
            "the earlier request {missing} really is absent"
        );
    }
    let dataforge = DataForgeEntry::read(&archive)?;
    let forge = dataforge.open()?;
    let pool = ThreadPoolBuilder::new().num_threads(1).build()?;
    let built = pool.install(|| {
        p4kx_export::build_ship_base_from(&archive, &dataforge, &ShipBaseOptions::new(UNIX_EPOCH))
    })?;
    assert!(
        built.is_complete(),
        "fixture failures: {:?}",
        built.failures()
    );

    let mut bytes = Vec::new();
    built.write_json(&mut bytes)?;
    let document: Value = serde_json::from_slice(&bytes)?;
    let rows = document["ships"].as_array().ok_or("standalone ships")?;
    assert_eq!(rows.len(), 3, "all three physical owners are exported");
    bytes.clear();
    built.write_ndjson(&mut bytes)?;
    let lines = std::str::from_utf8(&bytes)?
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<Vec<Value>, _>>()?;
    assert_eq!(rows.len(), lines.len(), "one NDJSON line per JSON row");
    for (row, line) in rows.iter().zip(&lines) {
        assert_eq!(
            row["recordIndex"], line["recordIndex"],
            "JSON and NDJSON name the same physical Record"
        );
        assert_eq!(
            row["fieldOrigins"][ADDRESS], line["fieldOrigins"][ADDRESS],
            "JSON and NDJSON retain the same implementation path origin"
        );
        verify_row(row, &document["provenance"], &archive, &forge)?;
        verify_row(line, &line["provenance"], &archive, &forge)?;
    }
    Ok(())
}

#[test]
fn unavailable_implementation_keeps_ship_without_file_origin() -> TestResult {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("Data.p4k");
    write_archive(&path, [TestEntry::stored(DIRECT_ENTRY, &b"<Parts/>"[..])])?;
    let archive = Archive::open(path)?;
    let files = ArchiveFiles::new(&archive);
    assert!(
        matches!(
            VehicleImplementation::read(&files, PRIMARY_CLASS, DIRECT_MISS, None),
            Err(LoadoutError::MissingVehicleImplementation { .. })
        ),
        "all implementation candidates for {PRIMARY_CLASS} are missing"
    );
    assert!(
        matches!(
            VehicleImplementation::read(&files, DIRECT_CLASS, DIRECT_REQUEST, None),
            Err(LoadoutError::VehicleImplementation { reason, .. })
                if reason.contains("root element is Parts")
        ),
        "the archive holds an implementation file with an invalid root for {DIRECT_CLASS}"
    );
    let built = p4kx_export::build_ship_base(&archive, &ShipBaseOptions::new(UNIX_EPOCH))?;
    assert!(
        built.is_complete(),
        "export failures: {:?}",
        built.failures()
    );
    let mut bytes = Vec::new();
    built.write_json(&mut bytes)?;
    let document: Value = serde_json::from_slice(&bytes)?;
    verify_unavailable_rows(document["ships"].as_array().ok_or("standalone ships")?)?;
    bytes.clear();
    built.write_ndjson(&mut bytes)?;
    let rows = std::str::from_utf8(&bytes)?
        .lines()
        .map(serde_json::from_str)
        .collect::<Result<Vec<Value>, _>>()?;
    verify_unavailable_rows(&rows)
}

fn verify_unavailable_rows(rows: &[Value]) -> TestResult {
    assert_eq!(rows.len(), 3, "all physical owners are exported");
    for class in [PRIMARY_CLASS, REUSED_CLASS, DIRECT_CLASS] {
        let row = rows
            .iter()
            .find(|row| row["className"] == class)
            .ok_or(class)?;
        assert_eq!(row.get("implementation"), Some(&Value::Null), "{class}");
        let origins = &row["fieldOrigins"];
        assert!(
            origins.is_object() && origins.get(ADDRESS).is_none(),
            "{class}: field origins omit the unavailable implementation file"
        );
    }
    Ok(())
}

fn write_archive(path: &Path, vehicle_entries: impl IntoIterator<Item = TestEntry>) -> TestResult {
    let mut database = p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8));
    for (guid, class, definition) in [
        (1, PRIMARY_CLASS, DIRECT_MISS),
        (2, REUSED_CLASS, DIRECT_MISS),
        (3, DIRECT_CLASS, DIRECT_REQUEST),
    ] {
        database = database.record(
            TestEntity::new(
                guid,
                class,
                format!("libs/foundry/records/entities/spaceships/path-{guid}.xml"),
            )
            .vehicle(definition, "")
            .record(),
        );
    }
    let mut archive =
        ArchiveBuilder::v2().entry(TestEntry::stored(r"Data\Game2.dcb", database.build()));
    for entry in vehicle_entries {
        archive = archive.entry(entry);
    }
    archive.write_to(path)?;
    Ok(())
}

fn verify_row(
    row: &Value,
    inventory: &Value,
    archive: &Archive,
    forge: &DataForge<'_>,
) -> TestResult {
    let index = u32::try_from(row["recordIndex"].as_u64().ok_or("physical Record index")?)?;
    let (class, request, entry) = match index {
        0 => (PRIMARY_CLASS, FALLBACK_REQUEST, FALLBACK_ENTRY),
        1 => (REUSED_CLASS, FALLBACK_REQUEST, FALLBACK_ENTRY),
        2 => (DIRECT_CLASS, DIRECT_REQUEST, DIRECT_ENTRY),
        _ => return Err("unexpected physical Ship Record".into()),
    };
    assert_eq!(row["className"], class, "class of physical Record {index}");
    assert_eq!(row.pointer(ADDRESS), Some(&json!(request)), "{class}");
    let origin = row["fieldOrigins"]
        .get(ADDRESS)
        .ok_or("implementation file origin")?;
    let fallback = request == FALLBACK_REQUEST;
    assert_eq!(
        origin["sourceSetComplete"],
        index != 1,
        "{class}: cache reuse retains the known inputs and leaves unobserved ancestry incomplete"
    );
    assert_eq!(origin["containsEncryptedSource"], fallback, "{class}");

    let all_uses = by_id(inventory, "uses")?;
    let uses = references(origin)?
        .into_iter()
        .map(|id| {
            all_uses
                .get(id)
                .copied()
                .ok_or("implementation path contributor")
        })
        .collect::<Result<Vec<_>, _>>()?;
    verify_physical_selection(&uses, inventory, archive, entry, fallback)?;

    if fallback {
        verify_fallback_selection(&uses, forge, index, class)?;
    } else {
        let authored = definition(forge, index, DIRECT_REQUEST)?;
        for role in ["payload", "conversion"] {
            assert!(has_use(&uses, &authored, role), "{class}: {role}");
        }
    }
    Ok(())
}

fn verify_fallback_selection(
    uses: &[&Value],
    forge: &DataForge<'_>,
    index: u32,
    class: &str,
) -> TestResult {
    let winning_name = record_name(0);
    for role in ["payload", "conversion"] {
        assert!(
            has_use(uses, &winning_name, role),
            "{class}: the first caller's name supplied the original winning request as {role}"
        );
    }
    let earlier_request = definition(forge, 0, DIRECT_MISS)?;
    assert!(
        has_use(uses, &earlier_request, "selector"),
        "{class}: the original definition selected both missing candidates"
    );
    assert!(
        !has_use(uses, &earlier_request, "payload"),
        "{class}: the missing definition supplied no output value"
    );
    assert_eq!(
        has_use(uses, &record_name(1), "selector"),
        index == 1,
        "only cache reuse selects the second caller's name"
    );
    if index == 1 {
        assert!(
            has_use(uses, &definition(forge, index, DIRECT_MISS)?, "selector"),
            "cache reuse selects the second caller's actual definition"
        );
        assert!(
            !has_use(uses, &record_name(index), "payload"),
            "{class}: the cached caller did not supply the winning path spelling"
        );
    }
    Ok(())
}

fn verify_physical_selection(
    uses: &[&Value],
    inventory: &Value,
    archive: &Archive,
    path: &str,
    fallback: bool,
) -> TestResult {
    let entry = archive
        .entries()
        .iter()
        .find(|entry| entry.path() == path)
        .ok_or("real Entry")?;
    let sources = by_id(inventory, "sources")?;
    let mut entry_path = false;
    let mut parsed_content = false;
    let mut directory_survey = false;
    for usage in uses
        .iter()
        .copied()
        .filter(|usage| usage["role"] == "selector")
    {
        let id = usage["source"].as_str().ok_or("selector source ID")?;
        let source = sources.get(id).ok_or("selector source")?;
        let location = &usage["location"];
        if location == &json!({"type": "metadata", "field": "path"}) {
            assert_eq!(
                usage["scope"], "archiveDirectoryMetadata",
                "{path} metadata scope"
            );
            assert_eq!(source["kind"], "archiveEntry", "{path} source kind");
            assert_eq!(source["entryIndex"], entry.index(), "{path} physical Entry");
            assert_eq!(
                source.pointer("/path/value"),
                Some(&json!(path)),
                "original Entry path"
            );
            entry_path = true;
        }
        if location["namespace"] == "loadoutFileRead" {
            verify_parsed_content(usage, source, location, entry.index(), path);
            parsed_content = true;
        }
        if location["type"] == "archiveDirectoryPaths" {
            verify_directory_survey(usage, source, location, archive.entries().len());
            directory_survey = true;
        }
    }
    assert!(entry_path, "the physical Entry path gated selection");
    assert!(
        parsed_content,
        "selection required successful content parsing"
    );
    assert_eq!(
        directory_survey, fallback,
        "only actual misses use the root survey"
    );
    Ok(())
}

fn verify_parsed_content(
    usage: &Value,
    source: &Value,
    location: &Value,
    entry_index: usize,
    path: &str,
) {
    assert_eq!(usage["scope"], "payload", "{path} parsed content scope");
    assert_eq!(location["field"], "content", "{path} parsed content field");
    assert_eq!(
        source["entryIndex"], entry_index,
        "{path} parsed physical Entry"
    );
    assert_eq!(
        source.pointer("/path/value"),
        Some(&json!(path)),
        "parsed Entry path"
    );
}

fn verify_directory_survey(usage: &Value, source: &Value, location: &Value, entries: usize) {
    assert_eq!(
        usage["scope"], "archiveDirectoryMetadata",
        "fallback survey scope"
    );
    assert_eq!(
        source["kind"], "archiveDirectory",
        "fallback survey source kind"
    );
    assert_eq!(
        location["startEntryIndex"], "0",
        "fallback survey starts at the root"
    );
    assert_eq!(
        location["endEntryIndex"],
        entries.to_string(),
        "fallback survey reaches the end of the admitted directory"
    );
}

fn has_use(uses: &[&Value], location: &Value, role: &str) -> bool {
    uses.iter()
        .any(|used| &used["location"] == location && used["role"] == role)
}

fn record_name(index: u32) -> Value {
    json!({
        "type": "subresource",
        "namespace": "dataforgeRecordHeader",
        "indices": [index.to_string()],
        "field": "recordName"
    })
}

fn definition(forge: &DataForge<'_>, index: u32, authored: &str) -> TestResult<Value> {
    let tree = forge.record(index).ok_or("original Ship Record")?.tree()?;
    let mut ordinal = None;
    tree.root().visit_owned_values(|visit| {
        if matches!(
            visit.steps(),
            [
                Step::Field("Components"),
                Step::Element(_),
                Step::Field("vehicleDefinition")
            ]
        ) && matches!(visit.value(), OriginalValue::String(value) if *value == authored)
        {
            ordinal = Some(visit.ordinal().to_string());
        }
    });
    Ok(json!({
        "type": "subresource",
        "namespace": "dataforgeValue",
        "indices": [index.to_string(), ordinal.ok_or("original vehicle definition value")?],
        "field": "$value"
    }))
}
