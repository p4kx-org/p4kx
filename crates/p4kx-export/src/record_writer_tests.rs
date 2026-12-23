// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::io::{self, Write};

use p4kx_extraction::CancelToken;

use super::Counting;

type TestResult = Result<(), Box<dyn Error>>;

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
