// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_dataforge::DataForge;
use p4kx_screens::{BrandStyleField, BrandStyleSelection, BrandStyleState, ScreenComposer};
use p4kx_testkit::{TestCanvas, TestDim, TestStyle, TestValue, TestWidget};

use super::{ALT_STYLE, BLUE, CANVAS, GREEN, NESTED, RED, SHARED, STYLE, canvas, fill};
use crate::support::{TestResult, database, guid_text, pixel, stage};

#[test]
fn a_dangling_first_brand_does_not_promote_the_next_group() -> TestResult {
    let root = canvas().brand_style(ALT_STYLE, vec![fill("alternate", BLUE)]);
    let bytes = database([
        root.record(),
        TestStyle::new(ALT_STYLE, "s_alt_hud", Vec::new()).record(),
    ]);
    let forge = DataForge::open(&bytes)?;
    let mut composer = ScreenComposer::new(&forge);
    for (code, colour, selection, complete) in [
        (None, RED, BrandStyleSelection::Selected, false),
        (Some("alt"), BLUE, BrandStyleSelection::Unselected, true),
        (
            Some("other"),
            RED,
            BrandStyleSelection::Indeterminate,
            false,
        ),
    ] {
        let screen = composer.compose(&guid_text(CANVAS), code)?;
        assert_eq!(pixel(&screen.rasterize(&stage())?.image, 5, 5), colour);
        assert_eq!(screen.report().is_complete(), complete);
        let [issue] = screen.report().brand_style_diagnostics.as_slice() else {
            return Err("expected exactly one unresolved brand".into());
        };
        assert_eq!(issue.canvas_guid.to_string(), guid_text(CANVAS));
        assert_eq!(issue.slot, 0);
        assert_eq!(issue.field, BrandStyleField::BrandIdentifier);
        assert_eq!(
            issue.target_guid.ok_or("dangling GUID")?.to_string(),
            guid_text(STYLE)
        );
        assert_eq!(issue.state, BrandStyleState::Missing);
        assert_eq!(issue.selection, selection);
    }
    Ok(())
}

#[test]
fn repeated_nested_canvases_report_the_original_shared_slot_once() -> TestResult {
    let holder = |name| {
        TestWidget::new("BuildingBlocks_WidgetCanvas", name)
            .size(TestDim::Fixed(10.0), TestDim::Fixed(10.0))
            .with("canvas", TestValue::Reference(CANVAS))
    };
    let outer = TestCanvas::new(NESTED, "outer", 10.0, 10.0)
        .widget(holder("one"))
        .widget(holder("two"));
    let inner = canvas().brand_group(ALT_STYLE, Some(SHARED), vec![fill("local", GREEN)]);
    let bytes = database([
        outer.record(),
        inner.record(),
        TestStyle::new(ALT_STYLE, "s_alt_hud", Vec::new()).record(),
    ]);
    let forge = DataForge::open(&bytes)?;
    let screen = ScreenComposer::new(&forge).compose(&guid_text(NESTED), Some("alt"))?;
    assert_eq!(screen.report().canvases, 3);
    assert!(
        !screen.report().is_complete(),
        "the selected shared style is missing"
    );
    let [unused, selected] = screen.report().brand_style_diagnostics.as_slice() else {
        return Err("expected both failures once per physical canvas".into());
    };
    assert_eq!(unused.selection, BrandStyleSelection::Unselected);
    assert_eq!(selected.canvas_guid.to_string(), guid_text(CANVAS));
    assert_eq!(selected.record_index, 1);
    assert_eq!(selected.field_path(), "brandStyles[1].sharedStyles");
    assert_eq!(
        selected.target_guid.ok_or("shared GUID")?.to_string(),
        guid_text(SHARED)
    );
    assert_eq!(selected.selection, BrandStyleSelection::Selected);
    assert_eq!(pixel(&screen.rasterize(&stage())?.image, 5, 5), GREEN);
    Ok(())
}

#[test]
fn a_null_identifier_has_no_target_and_a_null_shared_style_is_optional() -> TestResult {
    let root = TestCanvas::new(CANVAS, "null identifier", 10.0, 10.0)
        .brand_style(0, Vec::new())
        .widget(TestWidget::display("root"));
    let bytes = database([root.record()]);
    let forge = DataForge::open(&bytes)?;
    let screen = ScreenComposer::new(&forge).compose(&guid_text(CANVAS), None)?;
    let [issue] = screen.report().brand_style_diagnostics.as_slice() else {
        return Err("expected only the missing identifier".into());
    };
    assert_eq!(issue.field, BrandStyleField::BrandIdentifier);
    assert_eq!(issue.state, BrandStyleState::Missing);
    assert_eq!(issue.target_guid, None);
    Ok(())
}

#[test]
fn duplicate_targets_and_non_style_targets_are_distinct_failures() -> TestResult {
    let root = canvas().brand_style(NESTED, Vec::new());
    let bytes = database([
        root.record(),
        TestStyle::new(STYLE, "s_test_a", Vec::new()).record(),
        TestStyle::new(STYLE, "s_test_b", Vec::new()).record(),
        TestCanvas::new(NESTED, "wrong type", 10.0, 10.0).record(),
    ]);
    let forge = DataForge::open(&bytes)?;
    let screen = ScreenComposer::new(&forge).compose(&guid_text(CANVAS), None)?;
    let [duplicate, invalid] = screen.report().brand_style_diagnostics.as_slice() else {
        return Err("expected both unusable targets".into());
    };
    assert_eq!(duplicate.state, BrandStyleState::Ambiguous);
    assert_eq!(duplicate.selection, BrandStyleSelection::Selected);
    assert_eq!(invalid.state, BrandStyleState::Unreadable);
    assert_eq!(invalid.selection, BrandStyleSelection::Unselected);
    assert_eq!(pixel(&screen.rasterize(&stage())?.image, 5, 5), RED);
    Ok(())
}
