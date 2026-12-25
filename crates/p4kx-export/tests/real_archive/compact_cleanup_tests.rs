// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::fs;
use std::path::PathBuf;

use p4kx_extraction::OwnedOutputCleanupError;

use super::{Retention, TestResult};

#[cfg(panic = "unwind")]
#[test]
fn compact_cleanup_removes_private_files_and_preserves_the_panic() -> TestResult {
    use std::panic;
    use std::thread;

    let input = super::fixture()?;
    let mut path = PathBuf::new();
    let result = thread::scope(|scope| {
        scope
            .spawn(|| {
                input.scratch.with_candidate(|root| {
                    path = root.path().to_owned();
                    fs::write(path.join("owned"), b"owned")?;
                    panic::resume_unwind(Box::new("interrupted projection"))
                })
            })
            .join()
    });
    let payload = result.expect_err("the original panic must reach the caller");
    assert_eq!(
        payload.downcast_ref::<&str>().copied(),
        Some("interrupted projection"),
        "preserve the panic payload"
    );
    assert!(!path.try_exists()?, "remove the unwound private generation");
    Ok(())
}

#[test]
fn compact_cleanup_refuses_a_replacement_directory() -> TestResult {
    for failure in [None, Some("failed projection")] {
        let input = super::fixture()?;
        let moved = input.scratch.path().join("moved");
        let mut sentinel = PathBuf::new();
        let result = input.scratch.with_candidate(|root| {
            fs::write(root.path().join("owned"), b"owned")?;
            fs::rename(root.path(), &moved)?;
            fs::create_dir(root.path())?;
            sentinel = root.path().join("sentinel");
            fs::write(&sentinel, b"foreign")?;
            if let Some(message) = failure {
                return Err(message.into());
            }
            Ok(Retention::Discard)
        });
        let error = result.expect_err("report the rejected cleanup");
        if let Some(message) = failure {
            let primary = error.source().ok_or("lost projection failure")?;
            assert_eq!(primary.to_string(), message, "preserve the primary failure");
            assert!(
                error.to_string().contains("cleanup failed"),
                "report both failures"
            );
        } else {
            assert!(
                error.is::<OwnedOutputCleanupError>(),
                "preserve the cleanup failure"
            );
        }
        assert_eq!(
            fs::read(sentinel)?,
            b"foreign",
            "leave the replacement intact"
        );
        assert_eq!(
            fs::read(moved.join("owned"))?,
            b"owned",
            "retain the moved data"
        );
    }
    Ok(())
}
