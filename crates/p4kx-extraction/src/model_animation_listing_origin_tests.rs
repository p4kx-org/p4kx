// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;

use p4kx_testkit::{
    ArchiveBuilder, TestAnimation, TestDba, TestEntry, TestModel, TestTrack, test_key,
};
use serde_json::{Value, json};

use crate::model_info::ModelInfo;
use crate::{
    AnimationChoice, AnimationListing, AnimationSet, Archive, ArchiveModelAnimationSummary,
    ModelSource, PathIndex, TextureVerdicts,
};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const MODEL: &str = "Data\\Objects\\door.cgf";
const DATABASE: &str = "Data\\Objects\\pack.dba";
const CAF: &str = "Data\\Objects\\open.caf";

#[test]
fn the_listing_observes_original_duplicate_names_after_a_header_rejection() -> TestResult {
    let dir = tempfile::tempdir()?;
    let (archive, database) = fixture(&dir)?;
    let index = PathIndex::new(&archive);
    let plain = AnimationListing::from_archive(&index, MODEL, &[])?;
    let observed = AnimationListing::from_archive_with_origins(&index, MODEL, &[])?;
    assert_eq!(
        observed, plain,
        "listing values and ordering stay identical"
    );
    let model =
        ModelSource::from_index_with_listing_origins(&index, MODEL, &TextureVerdicts::new())?;
    let report = serde_json::to_value(ModelInfo::of_listing_with_submesh_origins(
        &model, &observed,
    )?)?;
    assert_eq!(
        report["animations"].as_array().ok_or("listed clips")?.len(),
        2,
        "an unrecognized CAF key encoding still lists from its header",
    );
    assert_eq!(
        report["animations"][1]["path"], "three/open.caf",
        "third authored row"
    );
    assert_eq!(
        report["animations"][1]["frames_per_second"], 27,
        "selected authored rate"
    );
    assert_physical_rate(&report, &database)?;
    assert_controller_counts(&report, &database)?;
    assert_unread(&report)?;

    let extra = [DATABASE.to_owned()];
    let explicit = AnimationListing::from_archive_with_origins(&index, MODEL, &extra)?;
    assert_eq!(
        explicit,
        AnimationListing::from_archive(&index, MODEL, &extra)?,
        "an explicitly decoded DBA preserves the ordinary listing values",
    );
    let explicit = serde_json::to_value(ModelInfo::of_listing_with_submesh_origins(
        &model, &explicit,
    )?)?;
    assert_physical_rate(&explicit, &database)?;
    assert_controller_counts(&explicit, &database)?;
    assert_decoded_count(&index)?;
    Ok(())
}

fn assert_decoded_count(index: &PathIndex<'_>) -> TestResult {
    let decoded = AnimationSet::from_archive(index, MODEL, &AnimationChoice::All, &[])?;
    let summary = ArchiveModelAnimationSummary::read(index, MODEL)?;
    assert_eq!(
        summary.clips,
        decoded.animations.len(),
        "MCP counts readable decoded clips"
    );
    assert_eq!(
        summary.unread.len(),
        decoded.unread.len(),
        "MCP counts unread decoded clips"
    );
    assert_eq!(
        summary.clips, 1,
        "MCP keeps the real decoding failure out of its readable count"
    );
    Ok(())
}

fn fixture(dir: &tempfile::TempDir) -> TestResult<(Archive, Vec<u8>)> {
    let path = dir.path().join("Data.p4k");
    let model = TestModel::cube();
    let database = TestDba::new()
        .animation(TestAnimation::new("one/open.caf", 0))
        .animation(TestAnimation::new("two/open.caf", 12).additive())
        .animation(
            TestAnimation::new("three/open.caf", 27)
                .track(TestTrack::new(1).positions(&[(0, [0.0; 3]), (27, [1.0; 3])])),
        )
        .bytes();
    let unknown_key_format = TestAnimation::new("open.caf", 31).track(
        TestTrack::new(1)
            .rotation_code(0x99)
            .rotations(&[(0, [0.0, 0.0, 0.0, 1.0])]),
    );
    ArchiveBuilder::new()
        .entry(TestEntry::stored(MODEL, model.cgf()))
        .entry(TestEntry::stored("Data\\Objects\\door.cgfm", model.cgfm()))
        .entry(TestEntry::stored(CAF, unknown_key_format.caf()))
        .entry(TestEntry::stored(DATABASE, database.clone()).encrypted())
        .write_to(&path)?;
    let archive = Archive::open_with_key(&path, Some(test_key()))?;
    Ok((archive, database))
}

fn assert_physical_rate(report: &Value, bytes: &[u8]) -> TestResult {
    let path = "/animations/1/frames_per_second";
    let origin = &report["fieldOrigins"][path];
    assert_eq!(
        origin["containsEncryptedSource"], true,
        "selected encrypted DBA"
    );
    let selected = source_use(report, path, "frames_per_second")?;
    let source = row(report, "/provenance/sources", &selected["source"])?;
    assert_eq!(source["path"]["value"], DATABASE, "original physical entry");
    assert_eq!(
        selected["role"], "conversion",
        "decode the original frame-rate word"
    );
    let coords = indices(selected)?;
    let [2, _, start, end] = coords.as_slice() else {
        return Err(format!("expected original third DBA ordinal: {coords:?}").into());
    };
    assert_eq!(
        bytes.get(*start..*end),
        Some(27_u16.to_le_bytes().as_slice()),
        "reported frame rate is backed by the actual rate bytes",
    );
    let path = "/animations/1/duration_seconds";
    for field in ["frames_per_second", "end_frame"] {
        let contribution = indices(source_use(report, path, field)?)?;
        assert_eq!(
            contribution.first(),
            Some(&2),
            "duration uses {field} from the same clip"
        );
    }
    Ok(())
}

fn assert_controller_counts(report: &Value, bytes: &[u8]) -> TestResult {
    assert_eq!(report["animations"][1]["tracks"], 1, "one track with keys");
    assert_eq!(report["animations"][1]["keys"], 2, "two authored keys");
    for field in ["tracks", "keys"] {
        let path = format!("/animations/1/{field}");
        let usage = source_use(report, &path, "controllerDescriptors")?;
        assert_eq!(
            usage["role"], "conversion",
            "decode the original declarations"
        );
        let coords = indices(usage)?;
        let [2, _, start, end] = coords.as_slice() else {
            return Err(format!("expected the original third descriptor block: {coords:?}").into());
        };
        let descriptors = bytes
            .get(*start..*end)
            .ok_or("source controller descriptors")?;
        assert_eq!(
            descriptors.len(),
            24,
            "rotation and translation descriptors"
        );
        assert_eq!(
            descriptors.first_chunk::<2>(),
            Some(&[0, 0]),
            "rotation count"
        );
        assert_eq!(
            descriptors.get(12..14),
            Some([2, 0].as_slice()),
            "translation count"
        );
        assert_eq!(
            report["fieldOrigins"][&path]["sourceSetComplete"], false,
            "earlier DBA block placement was not retained",
        );
    }
    Ok(())
}

fn assert_unread(report: &Value) -> TestResult {
    let path = "/unread_animations/0/name";
    let selected = indices(source_use(report, path, "databasePath")?)?;
    assert_eq!(
        selected.first(),
        Some(&0),
        "the skipped header retains its original DBA path"
    );
    assert_eq!(
        report["fieldOrigins"]["/unread_animations/0/reason"]["sourceUsesRefs"],
        json!([]),
        "a malformed header reason has no guessed coordinate",
    );
    let path = "/unread_animations/1/reason";
    let selected = source_use(report, path, "additive")?;
    assert_eq!(
        indices(selected)?.first(),
        Some(&1),
        "the additive rejection uses its own flag"
    );
    assert_eq!(
        selected["role"], "selector",
        "the additive flag selects rejection"
    );
    Ok(())
}

fn indices(site: &Value) -> TestResult<Vec<usize>> {
    site.pointer("/location/indices")
        .and_then(Value::as_array)
        .ok_or("coordinate cells")?
        .iter()
        .map(|cell| Ok(cell.as_str().ok_or("decimal coordinate")?.parse()?))
        .collect()
}

fn source_use<'a>(report: &'a Value, path: &str, field: &str) -> TestResult<&'a Value> {
    let refs = report["fieldOrigins"][path]["sourceUsesRefs"]
        .as_array()
        .ok_or("ordered evidence references")?;
    for id in refs {
        let usage = row(report, "/provenance/uses", id)?;
        if usage.pointer("/location/field").and_then(Value::as_str) == Some(field) {
            return Ok(usage);
        }
    }
    Err(format!("unresolved contribution {field} at {path}").into())
}

fn row<'a>(report: &'a Value, path: &str, id: &Value) -> TestResult<&'a Value> {
    report
        .pointer(path)
        .and_then(Value::as_array)
        .and_then(|rows| rows.iter().find(|row| row.get("id") == Some(id)))
        .ok_or_else(|| format!("unresolved {id} in {path}").into())
}
