// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{TestCondition, TestDim, TestModifier, TestStyleEntry, TestWidget};

use super::{MARK_TAG, canvas, square, tags};
use crate::support::{RED, TestResult, empty_at, red_at, render_with};

#[test]
fn enabling_a_template_limit_only_caps_at_zero_for_an_explicit_zero() -> TestResult {
    for explicit in [false, true] {
        let mut entry = TestStyleEntry::new("cap")
            .when(TestCondition::Tag(MARK_TAG))
            .set(TestModifier::Boolean("EnableMaxWidth", true));
        if explicit {
            entry = entry.set(TestModifier::Number("MaxSizeX", 0.0));
        }
        let canvas = canvas(40.0, 10.0).embedded(entry).widget(square(
            TestWidget::display("bar").tag(MARK_TAG).background(RED),
        ));
        let image = render_with(&canvas, tags())?;
        assert_eq!(red_at(&image, 5, 5), !explicit);
    }
    Ok(())
}

#[test]
fn proportional_limits_follow_the_bounded_other_axis() -> TestResult {
    for widget in [
        TestWidget::display("wide")
            .max_width(TestDim::Fixed(20.0))
            .max_height(TestDim::OfWidth(0.5)),
        TestWidget::display("tall")
            .max_height(TestDim::Fixed(10.0))
            .max_width(TestDim::OfHeight(2.0)),
    ] {
        let widget = widget
            .size(TestDim::Fixed(80.0), TestDim::Fixed(60.0))
            .background(RED);
        let image = render_with(&canvas(80.0, 60.0).widget(widget), tags())?;
        assert!(red_at(&image, 19, 9));
        assert!(empty_at(&image, 20, 5));
        assert!(empty_at(&image, 5, 10));
    }
    Ok(())
}

#[test]
fn styled_limits_use_their_own_units_and_switches() -> TestResult {
    let entry = TestStyleEntry::new("cap")
        .when(TestCondition::Tag(MARK_TAG))
        .set(TestModifier::Boolean("EnableMinWidth", false))
        .set(TestModifier::Boolean("EnableMaxHeight", true))
        .set(TestModifier::Number("MaxSizeY", 0.5))
        .set(TestModifier::Enumerated("MaxHeightBehavior", "Percent"));
    let canvas = canvas(40.0, 20.0)
        .embedded(entry)
        .widget(
            TestWidget::display("row")
                .flex("Row", "Start", "Stretch", 0.0)
                .lines("Stretch"),
        )
        .widget(
            TestWidget::display("icon")
                .parent("row")
                .tag(MARK_TAG)
                .size(TestDim::Fixed(10.0), TestDim::Auto)
                .min_width(TestDim::Fixed(30.0))
                .background(RED),
        );
    let image = render_with(&canvas, tags())?;
    assert!(red_at(&image, 9, 9));
    assert!(empty_at(&image, 10, 5));
    assert!(empty_at(&image, 5, 10));
    Ok(())
}
