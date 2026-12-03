// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::super::TestResult;

#[derive(Debug, thiserror::Error)]
#[error("both refresh branches failed (first {first:?}, second {second:?})")]
struct ParallelFailures {
    #[source]
    first: Box<dyn std::error::Error + Send + Sync>,
    second: Box<dyn std::error::Error + Send + Sync>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Schedule {
    Serial,
    Overlap,
}

impl Schedule {
    pub(super) fn configured() -> TestResult<Self> {
        match std::env::var("P4KX_CONSUMER_SCHEDULE") {
            Err(std::env::VarError::NotPresent) => Ok(Self::Serial),
            Err(error) => Err(error.into()),
            Ok(value) => match value.as_str() {
                "serial" => Ok(Self::Serial),
                "overlap" => Ok(Self::Overlap),
                _ => Err("expected serial or overlap for P4KX_CONSUMER_SCHEDULE".into()),
            },
        }
    }

    pub(super) fn pair<A, B: Send>(
        self,
        first: impl FnOnce() -> TestResult<A>,
        second: impl FnOnce() -> TestResult<B> + Send,
    ) -> TestResult<(A, B)> {
        if self == Self::Serial {
            return Ok((first()?, second()?));
        }
        std::thread::scope(|threads| {
            let worker = std::thread::Builder::new().spawn_scoped(threads, second)?;
            let left = first();
            let right = worker
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            match (left, right) {
                (Ok(left), Ok(right)) => Ok((left, right)),
                (Err(first), Err(second)) => Err(ParallelFailures { first, second }.into()),
                (Err(error), _) | (_, Err(error)) => Err(error),
            }
        })
    }
}

#[test]
fn schedules_preserve_results_and_join_started_workers_on_failure() -> TestResult {
    for schedule in [Schedule::Serial, Schedule::Overlap] {
        let pair = schedule.pair(|| Ok(1), || Ok(2))?;
        assert_eq!(pair, (1, 2), "return both route products in input order");

        let mut finished = false;
        let failed = schedule.pair(
            || Err::<(), _>("first route failed".into()),
            || {
                finished = true;
                Ok(())
            },
        );
        assert!(
            matches!(failed, Err(error) if error.to_string() == "first route failed"),
            "propagate the first error"
        );
        assert_eq!(
            finished,
            schedule == Schedule::Overlap,
            "join every started route before returning"
        );

        let failed = schedule.pair(|| Ok(()), || Err::<(), _>("second route failed".into()));
        assert!(
            matches!(failed, Err(error) if error.to_string().contains("second route failed")),
            "propagate the second error"
        );
    }
    Ok(())
}

#[test]
fn simultaneous_failures_keep_both_causes() -> TestResult {
    let result = Schedule::Overlap.pair(
        || Err::<(), _>(std::io::Error::other("first").into()),
        || Err::<(), _>(std::io::Error::other("second").into()),
    );
    let failures = result
        .err()
        .ok_or("expected failures")?
        .downcast::<ParallelFailures>()?;
    assert!(
        failures.first.is::<std::io::Error>() && failures.second.is::<std::io::Error>(),
        "preserve typed failures from both routes"
    );
    Ok(())
}
