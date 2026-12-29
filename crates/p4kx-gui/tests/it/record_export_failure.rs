// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{TestResult, database, opened, select_node, wait_for_the_end, window};
use p4kx_gui::TargetKind;

#[test]
fn failed_record_export_is_announced() -> TestResult {
    let (dir, mut model, out) = opened(&database())?;
    select_node(&mut model, "libs/foundry/records/entities/spaceships")?;
    let file = out.join("occupied");
    std::fs::write(&file, b"occupied")?;
    let (_dir, _, mut harness) = window((dir, model, file));
    harness.state_mut().begin_record_export();
    harness
        .state_mut()
        .record_export_setup_mut()
        .ok_or("no setup")?
        .set_kind(TargetKind::ExistingFolder);
    assert!(harness.state_mut().submit_record_export(|| {}));
    wait_for_the_end(&mut harness)?;
    crate::headless::assert_failure(&harness);
    Ok(())
}
