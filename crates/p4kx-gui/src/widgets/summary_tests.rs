// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::epaint::Shape;
use egui_kittest::{Harness, kittest::Queryable};

use super::summary::{Fact, FactsStrip};
use crate::theme::desktop::FACTS_PADDING_X;

const WIDTH: f32 = 200.0;

fn texts(shape: &Shape, found: &mut Vec<(String, f32)>) {
    match shape {
        Shape::Text(text) => {
            let rect = text.galley.rect.translate(text.pos.to_vec2());
            found.push((text.galley.text().to_owned(), rect.right()));
        }
        Shape::Vec(shapes) => shapes.iter().for_each(|one| texts(one, found)),
        _ => {}
    }
}

fn painted(facts: &[Fact<'_>]) -> Vec<(String, f32)> {
    let mut harness = Harness::builder()
        .with_context_setup(crate::theme::apply)
        .with_size([WIDTH, 60.0])
        .build_ui(|ui| {
            FactsStrip::lay_out(ui, facts)
                .show(ui, &crate::Texts::new(crate::Language::BritishEnglish));
        });
    harness.run_steps(2);
    let mut found = Vec::new();
    for clipped in &harness.output().shapes {
        texts(&clipped.shape, &mut found);
    }
    found
}

#[test]
fn a_long_value_is_cut_and_the_facts_after_it_are_left_out_with_an_ellipsis() {
    let found = painted(&[
        Fact {
            key: "Alpha",
            value: "a value far too long to fit into the narrow bar",
        },
        Fact {
            key: "Beta",
            value: "1",
        },
        Fact {
            key: "Gamma",
            value: "2",
        },
    ]);

    assert!(
        found
            .iter()
            .any(|(text, right)| text.starts_with("a value") && *right > WIDTH / 2.0),
        "the value is shown, cut to the room there is: {found:?}"
    );
    assert!(
        found.iter().any(|(text, _)| text == "…"),
        "the bar ends in an ellipsis: {found:?}"
    );
    assert!(
        found
            .iter()
            .all(|(text, _)| !text.contains("Beta") && !text.contains("Gamma")),
        "the later facts are left out: {found:?}"
    );
    assert!(
        found
            .iter()
            .all(|(_, right)| *right <= WIDTH - FACTS_PADDING_X),
        "nothing leaves the bar: {found:?}"
    );
}

#[test]
fn the_keyboard_opens_all_values_and_closes_the_sheet() {
    for language in [crate::Language::German, crate::Language::BritishEnglish] {
        let texts = crate::Texts::new(language);
        let title = texts.get(crate::Text::PreviewFacts);
        let mut host = Harness::builder()
            .with_context_setup(crate::theme::apply)
            .with_size([640.0, 400.0])
            .build_ui(|ui| {
                ui.set_width(WIDTH);
                FactsStrip::lay_out(
                    ui,
                    &[
                        Fact {
                            key: "File",
                            value: "a long file name with spaces in the first field",
                        },
                        Fact {
                            key: "Beta",
                            value: "42",
                        },
                    ],
                )
                .show(ui, &texts);
            });
        host.run();
        host.get_by_label(&title).focus();
        host.step();
        host.key_press(egui::Key::Enter);
        host.run();
        let _found = host.get_by_label("Beta");
        host.key_press(egui::Key::Escape);
        host.run();
        assert!(host.query_by_label("Beta").is_none());
    }
}

#[test]
fn facts_that_fit_are_all_shown_without_an_ellipsis() {
    let found = painted(&[
        Fact {
            key: "Alpha",
            value: "1",
        },
        Fact {
            key: "Beta",
            value: "2",
        },
    ]);

    assert!(
        found.iter().any(|(text, _)| text.contains("Beta")),
        "both: {found:?}"
    );
    assert!(
        found.iter().all(|(text, _)| !text.contains('…')),
        "no ellipsis: {found:?}"
    );
}
