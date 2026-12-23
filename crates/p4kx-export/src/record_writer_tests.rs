// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::fs::File;
use std::io::{self, Read, Seek as _, Write};

use p4kx_extraction::{
    Archive, ArchiveWriteProtection, CancelToken, ConflictPolicy, DataForgeEntry,
};
use sha2::{Digest as _, Sha256};

use super::{Counting, ZSTD_LEVEL};
use crate::{NDJSON_FILE, RecordExportOptions};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const SAMPLE: usize = 1_024;
const RUNS: usize = 3;
const BLOCK_BYTES: usize = 8 * 1024;

struct ShortWrites {
    interrupted: bool,
    data: Vec<u8>,
}

impl Write for ShortWrites {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if !self.interrupted {
            self.interrupted = true;
            return Err(io::ErrorKind::Interrupted.into());
        }
        let length = bytes.len().min(2);
        self.data.extend_from_slice(&bytes[..length]);
        Ok(length)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn short_writes_and_retry_count_only_accepted_bytes() -> TestResult {
    let source = b"{\"key\":1}\n";
    let sink = ShortWrites {
        interrupted: false,
        data: Vec::new(),
    };
    let mut counted = Counting::new(sink, None);
    counted.write_all(source)?;
    assert_eq!(counted.inner.data, source, "exact payload");
    assert_eq!(counted.count, u64::try_from(source.len())?, "logical size");
    Ok(())
}

#[test]
fn cancellation_and_frame_finalization_errors_reach_the_writer() -> TestResult {
    let cancel = CancelToken::new();
    let mut sink = Counting::new(io::sink(), Some(&cancel));
    cancel.cancel();
    assert!(sink.write_all(b"{}").is_err(), "cancelled write");
    assert_eq!(sink.count, 0, "cancelled bytes stay uncounted");
    let empty: &mut [u8] = &mut [];
    let frame = super::encoder(empty, 1, 0)?;
    assert!(
        frame.finish().is_err(),
        "the final frame needs a writable sink"
    );
    Ok(())
}

fn digest(mut input: impl Read) -> io::Result<[u8; 32]> {
    let mut hash = Sha256::new();
    let mut block = [0; BLOCK_BYTES];
    loop {
        let read = input.read(&mut block)?;
        if read == 0 {
            return Ok(hash.finalize().into());
        }
        hash.update(&block[..read]);
    }
}

fn encode(input: &mut File, output: impl Write) -> io::Result<u64> {
    let size = input.metadata()?.len();
    let mut frame = super::encoder(Counting::new(output, None), ZSTD_LEVEL, size)?;
    io::copy(input, &mut frame)?;
    let mut sink = frame.finish()?;
    sink.flush()?;
    Ok(sink.count)
}

#[derive(Debug, PartialEq, Eq)]
struct Output {
    plain: [u8; 32],
    origins: [u8; 32],
    frame: [u8; 32],
}

fn check_output(mut plain: File, proof: File) -> TestResult<Output> {
    let length = plain.metadata()?.len();
    let (copied, _) = p4kx_testkit::bench_once("NDJSON read to sink", || {
        io::copy(&mut plain, &mut io::sink())
    });
    assert_eq!(copied?, length, "all staged bytes");
    plain.rewind()?;
    let (size, _) = p4kx_testkit::bench_once("NDJSON zstd to sink with finish", || {
        encode(&mut plain, io::sink())
    });
    plain.rewind()?;
    let mut packed = tempfile::tempfile()?;
    let (written, _) = p4kx_testkit::bench_once("NDJSON zstd to file with finish", || {
        encode(&mut plain, &mut packed)
    });
    let bytes = written?;
    assert_eq!(size?, bytes, "sink and file compressed size");
    writeln!(
        io::stderr().lock(),
        "BENCH NDJSON bytes {length} compressed {bytes}"
    )?;
    plain.rewind()?;
    packed.rewind()?;
    let expected = digest(plain)?;
    assert_eq!(
        digest(zstd::Decoder::new(&packed)?)?,
        expected,
        "decoded bytes"
    );
    packed.rewind()?;
    Ok(Output {
        plain: expected,
        origins: digest(proof)?,
        frame: digest(packed)?,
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
    let stride = (forge.records().count() / SAMPLE).max(1);
    let records: Vec<_> = forge.records().step_by(stride).take(SAMPLE).collect();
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
        let (summary, _) =
            p4kx_testkit::bench_once("NDJSON projection and publication with origins", || {
                crate::write_ndjson_with_origins(
                    &entry,
                    &forge,
                    &records,
                    destination.path(),
                    &options,
                )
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
        )?;
        if let Some(expected) = &reference {
            assert_eq!(&output, expected, "repeat payload, frame and companion");
        } else {
            reference = Some(output);
        }
    }
    Ok(())
}
