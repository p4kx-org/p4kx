// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::{AnimationController, CorruptAnimation};

use super::TestResult;

pub(super) fn assert_bitmap_keys(keyed: &AnimationController<'_>) -> TestResult {
    let rotation = keyed.decode_rotation()?.ok_or("rotation ranges")?;
    let translation = keyed.decode_translation()?.ok_or("translation ranges")?;
    let at = keyed.table_range().start;
    let rotation_source = keyed.rotation();
    let translation_source = keyed.translation();
    assert_range(
        &rotation.frame_range,
        at + u64::from(rotation_source.time_offset),
        9,
    );
    assert_range(
        &rotation.value_range,
        at + u64::from(rotation_source.value_offset),
        18,
    );
    assert_range(
        &translation.frame_range,
        at + u64::from(translation_source.time_offset),
        8,
    );
    assert_range(
        &translation.value_range,
        at + u64::from(translation_source.value_offset),
        36,
    );
    let decoded = keyed.decode()?.ok_or("decoded controller")?;
    assert_eq!(
        decoded.rotations.ok_or("rotations")?.frames,
        [2, 15, 39],
        "rotation frames"
    );
    let positions = decoded.translations.ok_or("translations")?;
    assert_eq!(positions.frames, [3, 29], "translation frames");
    for (actual, expected) in positions
        .values
        .iter()
        .flatten()
        .zip([0.0, 2.0, 3.0, 1.0, 5.0, 9.0])
    {
        assert!(
            (actual - expected).abs() < 1e-3,
            "decoded axis {actual} differs from {expected}"
        );
    }
    Ok(())
}

pub(super) fn assert_independent_channels(controller: &AnimationController<'_>) -> TestResult {
    assert_eq!(
        controller.rotation().packed_format,
        0x8540,
        "original rotation word"
    );
    let translations = controller
        .decode_translation()?
        .ok_or("usable translation")?;
    assert_eq!(
        translations.keys.frames,
        [1, 7],
        "independent translation frames"
    );
    assert!(
        matches!(
            controller.decode(),
            Err(CorruptAnimation::UnknownFormat {
                kind: "rotation",
                code: 0x85
            })
        ),
        "the combined decoder reports the unsupported rotation"
    );
    Ok(())
}

fn assert_range(range: &std::ops::Range<u64>, start: u64, len: u64) {
    assert_eq!(*range, start..start + len, "exact encoded interval");
}
