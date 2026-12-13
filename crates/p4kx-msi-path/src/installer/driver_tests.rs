// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::Cell;

use crate::installer::arguments::{Command, Invocation, Stage};
use crate::installer::binding::Binding;
use crate::installer::caller::Caller;
use crate::installer::driver::{self, DriverError};
use crate::installer::fault::Fault;
use crate::installer::invocation_nonce::{InvocationNonce, NonceError};
use crate::installer::journal_codec;
use crate::installer::notification::{Failure, FailureKind, Report, Stop};
use crate::installer::raw_path::StringKind;
use crate::installer::reservation;
use crate::installer::reservation_identity::Identity;
use crate::installer::state::Phase;
use crate::installer::tests::reservation::caller;
use crate::installer::tests::{self, Memory, TestResult};

fn request(stage: Stage, expected: u64, caller: &Caller) -> Command {
    Command::Transaction(Invocation {
        stage,
        binding: Binding::for_caller(expected, caller),
    })
}

const fn no_random() -> Result<InvocationNonce, NonceError> {
    Err(NonceError::ReservedValue)
}

fn complete() -> Report {
    Report {
        stop: Stop::Complete,
        acknowledged: 1,
        vanished: 0,
        excluded_own_process: 0,
        timed_out: 0,
    }
}

fn run(
    store: &mut Memory,
    stage: Stage,
    expected: u64,
    caller: &Caller,
) -> Result<(), DriverError<Fault>> {
    if stage == Stage::Prepare
        && store.state.sequence == expected
        && store.state.reservation.is_none()
    {
        tests::reservation::reserve(store, caller.clone()).map_err(DriverError::Store)?;
    }
    driver::execute(store, request(stage, expected, caller), no_random, || {
        Ok(complete())
    })
}

#[test]
fn transaction_phases_persist_receipts_without_desktop_delivery() -> TestResult {
    let original = tests::path(";;A;;", StringKind::Expandable);
    let mut store = tests::memory(original.clone());
    let caller = caller(1)?;
    let notifications = Cell::new(0);
    tests::reservation::reserve(&mut store, caller.clone())?;
    for stage in [Stage::Preflight, Stage::Prepare, Stage::Prepare] {
        driver::execute(&mut store, request(stage, 0, &caller), no_random, || {
            notifications.set(notifications.get() + 1);
            Ok(complete())
        })?;
        assert_eq!(
            store.state.path, original,
            "preparation never edits the source PATH"
        );
    }
    let encoded = journal_codec::encode(&store.state)?;
    store.state = journal_codec::decode(&encoded)?;
    assert_eq!(
        store.state.journal.as_ref().map(|record| &record.caller),
        Some(&caller),
        "durable reload retains the exact nonce-bound caller"
    );
    for stage in [Stage::Apply, Stage::Apply, Stage::Commit, Stage::Commit] {
        driver::execute(&mut store, request(stage, 0, &caller), no_random, || {
            notifications.set(notifications.get() + 1);
            Ok(complete())
        })?;
    }
    assert_eq!(
        notifications.get(),
        0,
        "transaction actions do not call the notifier"
    );
    assert_eq!(
        store.state.journal.as_ref().map(|record| record.phase),
        Some(Phase::Committed),
        "the terminal proof remains available to the matching rollback callback"
    );
    Ok(())
}

#[test]
fn another_invocation_cannot_replay_any_phase_of_a_terminal_receipt() -> TestResult {
    let mut store = tests::memory(tests::path("A", StringKind::Expandable));
    let original = caller(1)?;
    run(&mut store, Stage::Prepare, 0, &original)?;
    run(&mut store, Stage::Apply, 0, &original)?;
    run(&mut store, Stage::Commit, 0, &original)?;
    let before = store.state.clone();
    let later = caller(2)?;
    for stage in [Stage::Prepare, Stage::Apply, Stage::Commit, Stage::Rollback] {
        let result = run(&mut store, stage, 0, &later);
        assert!(
            matches!(result, Err(DriverError::Store(Fault::WrongTransaction))),
            "same product/package/sequence does not transfer a prior invocation's receipt"
        );
        assert_eq!(
            store.state, before,
            "failed replay cannot change PATH, phase or ownership"
        );
    }
    Ok(())
}

#[test]
fn competing_prepares_never_replace_the_first_active_binding() -> TestResult {
    let mut store = tests::memory(tests::path("A", StringKind::Plain));
    run(&mut store, Stage::Prepare, 0, &caller(1)?)?;
    let prepared = store.state.clone();
    assert!(
        matches!(
            run(&mut store, Stage::Prepare, 0, &caller(2)?),
            Err(DriverError::Store(Fault::WrongTransaction))
        ),
        "the first durable reservation owns its exact receipt"
    );
    assert_eq!(
        store.state, prepared,
        "a concurrent prepare cannot retarget AppSearch to another invocation"
    );
    Ok(())
}

#[test]
fn fresh_install_after_explicit_cancellation_and_rollback_preserves_foreign_edits() -> TestResult {
    let mut store = tests::memory(tests::path("A", StringKind::Expandable));
    let pending = reservation::create(
        &mut store,
        Identity {
            product: 10,
            package: 100,
            nonce: caller(1)?.nonce,
        },
    )?;
    let edited = tests::path("A;;B;", StringKind::Expandable);
    store.state.path = edited.clone();
    let before = store.state.clone();
    assert_eq!(
        tests::reservation::reserve(&mut store, caller(2)?),
        Err(Fault::PendingReservation),
        "a new package must leave the neutral reservation intact"
    );
    assert_eq!(store.state, before, "no automatic cleanup");
    reservation::cancel(&mut store, pending)?;
    let interrupted = caller(3)?;
    for stage in [Stage::Prepare, Stage::Apply, Stage::Rollback] {
        run(&mut store, stage, 0, &interrupted)?;
    }
    store.state = journal_codec::decode(&journal_codec::encode(&store.state)?)?;
    assert_eq!(store.state.path, edited, "rollback preserves foreign edits");
    assert!(store.state.owner.is_none(), "rollback releases ownership");

    let retry = Caller {
        product: 2,
        package: 102,
        ..caller(4)?
    };
    for stage in [Stage::Prepare, Stage::Apply, Stage::Commit] {
        run(&mut store, stage, 1, &retry)?;
    }
    let committed = store.state.clone();
    let delivery = driver::execute(&mut store, Command::Notify, no_random, || {
        Ok(Report {
            timed_out: 1,
            ..complete()
        })
    });
    assert!(matches!(
        delivery,
        Err(DriverError::IncompleteNotification(_))
    ));
    assert_eq!(
        store.state, committed,
        "timeout preserves the fresh install"
    );
    assert_eq!(committed.sequence, 2, "one receipt per prepared attempt");
    assert!(
        committed.owner.is_some(),
        "fresh installation owns its entry"
    );
    assert_ne!(committed.path, edited, "the current entry was inserted");
    Ok(())
}

#[test]
fn a_failed_desktop_notification_leaves_the_committed_path_intact() -> TestResult {
    let original = tests::path(";A;;B;", StringKind::Expandable);
    let mut store = tests::memory(original.clone());
    let caller = caller(3)?;
    for stage in [Stage::Prepare, Stage::Apply, Stage::Commit] {
        run(&mut store, stage, 0, &caller)?;
    }
    let committed = store.state.clone();
    assert_ne!(committed.path, original, "apply must update PATH");
    let result = driver::execute(&mut store, Command::Notify, no_random, || {
        Err(Failure {
            kind: FailureKind::Native(5),
            progress: Report {
                acknowledged: 0,
                ..complete()
            },
        })
    });
    assert!(
        matches!(result, Err(DriverError::Notification(error)) if error.kind == FailureKind::Native(5)),
        "the notification action retains the native failure"
    );
    assert_eq!(store.state, committed, "delivery cannot alter the receipt");
    run(&mut store, Stage::Rollback, 0, &caller)?;
    assert_eq!(
        store.state.path, original,
        "rollback preserves the original PATH"
    );
    let restored = store.state.clone();
    for stop in [Stop::WindowLimit, Stop::Deadline, Stop::Complete] {
        let result = driver::execute(&mut store, Command::Notify, no_random, || {
            Ok(Report {
                stop,
                timed_out: u32::from(stop == Stop::Complete),
                ..complete()
            })
        });
        assert!(
            matches!(result, Err(DriverError::IncompleteNotification(report)) if report.stop == stop),
            "delivery keeps the precise stop or timeout"
        );
        assert_eq!(
            store.state, restored,
            "delivery cannot reverse compensation"
        );
    }
    Ok(())
}
