// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs;

use p4kx_extraction::{Archive, Filter};
use p4kx_media::{
    ArchiveProvider, Capability, ExportOutcome, MaterialProvider, MediaError, MediaKind,
    MediaWriter, Projection, Provider, ProviderRegistry, RootSource, SourceContext,
};
use p4kx_testkit::{ArchiveBuilder, TestEntry};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};

use super::build_origin_fixture::{self as fixture, Channel, Input, TestResult};
use super::build_origin_support;

const FLAGS: &str = "/data/installation_flags";
const INDEX_FLAGS: &str = "/source/installation_flags";
const INDEX_STREAM: &str = "indexInstallationFlags";
const TEST_FLAGS: u8 = 0x80;
const TRAILER_BYTES: usize = 175;
const FLAGS_IN_TRAILER: usize = 104;

#[test]
fn v2_root_installation_flags_cite_one_original_directory_byte() -> TestResult {
    let (channel, offset) = v2()?;
    let options = fixture::options();
    let registry = fixture::registry()?;
    let run = channel.export("media", &options, &registry)?;
    assert_eq!(
        run.root()?.1.pointer(FLAGS),
        Some(&json!(TEST_FLAGS)),
        "the payload retains the original flags byte"
    );
    let field = run.field("records", FLAGS)?;
    assert_eq!(
        field.get("containsEncryptedSource"),
        Some(&Value::Bool(false))
    );
    assert_eq!(field.get("sourceSetComplete"), Some(&Value::Bool(true)));
    assert_eq!(
        fixture::references(run.field(INDEX_STREAM, INDEX_FLAGS)?)?,
        fixture::references(field)?,
        "both actual placements share the original trailer byte use",
    );
    let contributions = run.contributions(field)?;
    let [used] = contributions.as_slice() else {
        return Err("expected one installation flags contributor".into());
    };
    assert_eq!(used.get("role"), Some(&json!("payload")));
    assert_eq!(used.get("effectiveEncryption"), Some(&json!("unencrypted")));
    assert_eq!(
        used.get("location"),
        Some(&json!({
            "type": "subresource",
            "namespace": "archiveV2Trailer",
            "indices": [offset.to_string(), (offset + 1).to_string()],
            "field": "flags"
        })),
        "the original range is half-open and covers the flags alone"
    );
    assert_eq!(
        run.physical(used)?.get("kind"),
        Some(&json!("archiveDirectory"))
    );
    assert!(matches!(
        p4kx_media::export_with(&channel.archive, &run.output, &options, &registry)?,
        ExportOutcome::Skipped { .. }
    ));
    Ok(())
}

#[test]
fn missing_and_detached_installation_flags_keep_unknown_origin() -> TestResult {
    let v1 = Channel::new(Input::Missing, false)?;
    let options = fixture::options();
    let absent = v1.export("absent", &options, &fixture::registry()?)?;
    assert_eq!(absent.root()?.1.pointer(FLAGS), Some(&Value::Null));
    build_origin_support::unknown(&absent, "records", FLAGS)?;
    build_origin_support::unknown(&absent, INDEX_STREAM, INDEX_FLAGS)?;
    check_index_scope(&absent, b"null")?;

    let (channel, _) = v2()?;
    let registry = ProviderRegistry::try_new(vec![Box::new(DetachedArchiveProvider)])?;
    let detached = channel.export("detached", &options, &registry)?;
    assert_eq!(detached.root()?.1.pointer(FLAGS), Some(&json!(TEST_FLAGS)));
    build_origin_support::unknown(&detached, "records", FLAGS)?;
    assert_eq!(
        detached.field(INDEX_STREAM, INDEX_FLAGS)?["sourceSetComplete"],
        true,
        "the Index uses the producer's actual root regardless of detached provider values",
    );
    Ok(())
}

#[test]
fn index_installation_flags_survive_an_unselected_archive_provider_and_excluded_entries()
-> TestResult {
    let (channel, offset) = v2()?;
    let mut options = fixture::options();
    options.kinds = vec![MediaKind::Material];
    options.include = Some(Filter::parse("*.missing")?);
    let registry = ProviderRegistry::try_new(vec![Box::new(MaterialProvider::default())])?;
    let run = channel.export("only-material", &options, &registry)?;
    assert!(
        run.records.is_empty() && !run.base.join("archive.jsonl").exists(),
        "the Index trailer byte is independent of the Archive provider",
    );
    assert_eq!(
        run.index.source.installation_flags,
        Some(TEST_FLAGS),
        "the producer retains the original byte even with no matched entries",
    );
    let field = run.field(INDEX_STREAM, INDEX_FLAGS)?;
    assert_eq!(
        field["containsEncryptedSource"], false,
        "the root trailer byte belongs to the clear root directory",
    );
    assert_eq!(
        field["sourceSetComplete"], true,
        "only the actual producer-owned flags byte is needed",
    );
    let uses = run.contributions(field)?;
    let [trailer_byte] = uses.as_slice() else {
        return Err("the single original trailer byte".into());
    };
    assert_eq!(
        trailer_byte.pointer("/location/indices"),
        Some(&json!([offset.to_string(), (offset + 1).to_string()])),
        "the exact trailer byte is still selected",
    );
    check_index_scope(&run, TEST_FLAGS.to_string().as_bytes())
}

fn check_index_scope(run: &fixture::Run, expected: &[u8]) -> TestResult {
    let actual: Vec<_> = run
        .fields
        .iter()
        .filter(|row| {
            row.pointer("/scope/stream/type").and_then(Value::as_str) == Some(INDEX_STREAM)
                && row["type"] == "occurrence"
        })
        .collect();
    let [occurrence] = actual.as_slice() else {
        return Err("the exact flags projection occurs once".into());
    };
    let digest = p4kx_extraction::Checksum::Sha256(Sha256::digest(expected).into()).hex();
    assert_eq!(
        occurrence["payload_sha256"], digest,
        "the hash binds exactly the canonical u8 or null, without a newline",
    );
    let receipts = run
        .index
        .field_origins
        .as_ref()
        .ok_or("actual origin receipts")?;
    let streams: Vec<_> = receipts
        .streams
        .iter()
        .filter(|summary| summary.stream == p4kx_media::OriginStream::IndexInstallationFlags)
        .collect();
    let [summary] = streams.as_slice() else {
        return Err("one flags stream receipt".into());
    };
    assert_eq!(
        summary.occurrences.get(),
        1,
        "the zero ordinal appears once"
    );
    assert_eq!(
        summary.fields.get(),
        1,
        "a nullable scalar has no child nodes"
    );
    Ok(())
}

fn v2() -> TestResult<(Channel, usize)> {
    let folder = tempfile::tempdir()?;
    let mut bytes = ArchiveBuilder::v2()
        .entry(TestEntry::stored("Data/a.bin", b"synthetic payload"))
        .build();
    let offset = bytes.len() - TRAILER_BYTES + FLAGS_IN_TRAILER;
    *bytes
        .get_mut(offset)
        .ok_or("synthetic v2 installation byte")? = TEST_FLAGS;
    let path = folder.path().join("Data.p4k");
    fs::write(&path, bytes)?;
    let archive = Archive::open(path)?;
    Ok((Channel { folder, archive }, offset))
}

struct DetachedArchiveProvider;

impl Provider for DetachedArchiveProvider {
    fn capability(&self) -> Capability {
        ArchiveProvider.capability()
    }

    fn root(&self, root: &RootSource, writer: &mut MediaWriter<'_>) -> Result<(), MediaError> {
        let detached = serde_json::to_value(root)
            .and_then(serde_json::from_value)
            .map_err(|cause| MediaError::Contract(cause.to_string()))?;
        ArchiveProvider.root(&detached, writer)
    }

    fn source(
        &self,
        context: &SourceContext<'_>,
        writer: &mut MediaWriter<'_>,
    ) -> Result<Projection, MediaError> {
        ArchiveProvider.source(context, writer)
    }
}
