// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::fs::File;
use std::io::{self, Read, Write};

use p4kx_export::{NDJSON_FILE, RecordExportOptions, ZSTD_LEVEL, write_ndjson_with_origins};
use p4kx_extraction::{
    Archive, ArchiveWriteProtection, CancelToken, ConflictPolicy, DataForgeEntry, JsonLayout,
    Record, RecordJson, RecordStreamInput, RecordStreamRows, TreeBuilder,
};
use p4kx_testkit::bench_once;
use sha2::Sha256;
use zstd::{Decoder, Encoder};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const SAMPLE: usize = 1_024;
const RUNS: usize = 3;

#[derive(Default)]
struct CountedDigest {
    bytes: u64,
    hash: Sha256,
}

#[derive(Debug, PartialEq, Eq)]
struct Output {
    bytes: u64,
    digest: [u8; 32],
}

impl Write for CountedDigest {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        use sha2::Digest as _;

        self.bytes += u64::try_from(data.len()).map_err(io::Error::other)?;
        self.hash.update(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl CountedDigest {
    fn finish(self) -> Output {
        use sha2::Digest as _;

        Output {
            bytes: self.bytes,
            digest: self.hash.finalize().into(),
        }
    }
}

fn digest(mut input: impl Read) -> io::Result<Output> {
    let mut sink = CountedDigest::default();
    io::copy(&mut input, &mut sink)?;
    Ok(sink.finish())
}

fn project(input: RecordStreamInput<'_, '_>, records: &[Record<'_>]) -> TestResult<Output> {
    let mut scratch = Vec::new();
    let mut trees = TreeBuilder::new();
    let mut writer = RecordJson::new(JsonLayout::Compact);
    let mut sink = CountedDigest::default();
    for record in records {
        scratch.clear();
        let tree = trees.build_positioned_partial(record)?;
        let rows =
            RecordStreamRows::write_json(input, &mut writer, &tree, &mut scratch, None, None)?;
        sink.write_all(&scratch)?;
        drop(std::hint::black_box(rows));
    }
    Ok(sink.finish())
}

fn encode(input: &mut File, output: impl Write) -> io::Result<()> {
    let mut frame = Encoder::new(output, ZSTD_LEVEL)?;
    frame.set_pledged_src_size(Some(input.metadata()?.len()))?;
    frame.include_checksum(true)?;
    io::copy(input, &mut frame)?;
    frame.finish()?.flush()
}

struct FailedFlush;

impl Write for FailedFlush {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::other("flush failure"))
    }
}

#[test]
fn encode_propagates_final_frame_and_flush_errors() -> TestResult {
    let mut empty = tempfile::tempfile()?;
    let sink: &mut [u8] = &mut [];
    assert!(
        matches!(encode(&mut empty, sink), Err(error) if error.kind() == io::ErrorKind::WriteZero),
        "the empty frame still needs output"
    );
    assert!(
        matches!(encode(&mut empty, FailedFlush), Err(error) if error.to_string() == "flush failure"),
        "flush the finished frame"
    );
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
struct Published {
    plain: Output,
    origins: Output,
    frame: Output,
}

fn check_output(mut plain: File, proof: File, expected: &Output) -> TestResult<Published> {
    use std::io::Seek as _;

    let output = digest(&plain)?;
    assert_eq!(&output, expected, "projected bytes and published bytes");
    plain.rewind()?;
    let mut sink = CountedDigest::default();
    bench_once("NDJSON zstd to digest with finish", || {
        encode(&mut plain, &mut sink)
    })
    .0?;
    plain.rewind()?;
    let mut packed = tempfile::tempfile()?;
    bench_once("NDJSON zstd to file with finish", || {
        encode(&mut plain, &mut packed)
    })
    .0?;
    packed.rewind()?;
    let frame = digest(&packed)?;
    assert_eq!(frame, sink.finish(), "sink and file compressed bytes");
    packed.rewind()?;
    assert_eq!(digest(Decoder::new(&packed)?)?, output, "decoded bytes");
    writeln!(
        io::stderr().lock(),
        "BENCH NDJSON bytes {} compressed {}",
        output.bytes,
        frame.bytes
    )?;
    Ok(Published {
        plain: output,
        origins: digest(proof)?,
        frame,
    })
}

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and pass --ignored"]
fn bench_record_writer() -> TestResult {
    if !p4kx_testkit::bench_enabled() {
        return Ok(());
    }
    let path = p4kx_testkit::real_archive_path()?;
    let archive = Archive::open_with_key(&path, Some(p4kx_testkit::real_archive_key()?))?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let input = RecordStreamInput::new(&entry, &forge)?;
    let order = forge.path_order();
    let records = order
        .iter()
        .step_by((order.len() / SAMPLE).max(1))
        .take(SAMPLE)
        .map(|&index| forge.record(index).ok_or("missing selected Record"))
        .collect::<Result<Vec<_>, _>>()?;
    assert!(!records.is_empty(), "the benchmark needs physical Records");
    let cancel = CancelToken::new();
    let protection = ArchiveWriteProtection::new(&path, cancel.flag())?;
    let options = RecordExportOptions {
        policy: ConflictPolicy::Overwrite,
        protection: Some(&protection),
        cancel: Some(&cancel),
        ..RecordExportOptions::default()
    };
    let destination = tempfile::tempdir()?;
    let mut reference = None;
    for _ in 0..RUNS {
        let expected = bench_once("NDJSON observed projection to digest", || {
            project(input, &records)
        })
        .0?;
        let (summary, _) = bench_once("NDJSON projection and publication with origins", || {
            write_ndjson_with_origins(&entry, &forge, &records, destination.path(), &options)
        });
        assert!(
            summary.is_complete(),
            "Record payload and origins must commit"
        );
        assert_eq!(summary.written(), records.len(), "all selected Records");
        let [proof] = summary.origin_receipts() else {
            return Err("expected one NDJSON companion".into());
        };
        let output = check_output(
            File::open(destination.path().join(NDJSON_FILE))?,
            File::open(proof)?,
            &expected,
        )?;
        if let Some(first) = &reference {
            assert_eq!(&output, first, "repeat payload, frame and companion");
        } else {
            reference = Some(output);
        }
    }
    Ok(())
}
