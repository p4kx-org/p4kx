// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use egui::Ui;
use flieder_egui::progress::{self, Count, Task};

use super::extraction::number;
use crate::widgets::button::Kind;
use crate::widgets::frames;
use crate::{ExtractionText, Text, Texts};

pub(super) struct Status {
    pub(super) label: String,
    pub(super) count: Option<Count>,
}

impl Status {
    pub(super) const fn waiting(label: String) -> Self {
        Self { label, count: None }
    }

    pub(super) fn records(
        texts: &Texts,
        key: impl Into<Text>,
        done: usize,
        total: usize,
        waiting: impl Into<Text>,
    ) -> Self {
        Self::entries(texts, key, (done, total), None, waiting)
    }

    pub(super) fn entries(
        texts: &Texts,
        key: impl Into<Text>,
        (done, total): (usize, usize),
        bytes: Option<Count>,
        waiting: impl Into<Text>,
    ) -> Self {
        let Some(count) = bytes.or_else(|| Count::new(done as u64, total as u64)) else {
            return Self::waiting(texts.get(waiting));
        };
        let label = texts.format(
            key,
            &[
                ("done", number(texts, done.min(total))),
                ("total", number(texts, total)),
                ("percent", f64::from(count.percent()).into()),
            ],
        );
        Self {
            label,
            count: Some(count),
        }
    }

    pub(super) fn window(self, ui: &mut Ui, texts: &Texts, name: &str, cancelling: bool) -> bool {
        if cancelling {
            show(
                ui,
                name,
                Task::Cancelling(&texts.get(ExtractionText::Cancelling)),
            );
            return false;
        }
        show(ui, name, phase(&self.label, self.count));
        frames::foot_rule(ui);
        frames::foot_action(ui, &texts.get(ExtractionText::Cancel), Kind::Ghost)
    }
}

pub(super) fn phase(label: &str, count: Option<Count>) -> Task<'_> {
    count.map_or(Task::Waiting(label), |count| Task::Running(count, label))
}

pub(super) fn show(ui: &mut Ui, name: &str, phase: Task<'_>) {
    progress::task(ui, ui.make_persistent_id("task-progress"), name, phase);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ExtractionText as T, Language};
    use egui::accesskit::Role;
    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };

    #[test]
    fn spoken_and_displayed_progress_share_the_whole_percentage() {
        for language in [Language::German, Language::BritishEnglish] {
            let texts = Texts::new(language);
            let name = texts.get(T::RunningTitle);
            let mut host = Harness::builder().build_ui_state(
                |ui, pair: &mut (u64, u64)| {
                    let count = Count::new(pair.0, pair.1);
                    let status =
                        Status::entries(&texts, T::Progress, (1, 2), count, T::RunningTitle);
                    show(ui, &name, phase(&status.label, status.count));
                },
                (0, 100),
            );
            let steps = (0..=100).map(|step| (step, 100, step)).chain([
                (575, 1000, 57),
                (9999, 10000, 99),
                (u64::MAX - 1, u64::MAX, 99),
                (u64::MAX, 1, 100),
            ]);
            for (done, total, expected) in steps {
                *host.state_mut() = (done, total);
                host.run();
                let bar = host.get_by_role_and_label(Role::ProgressIndicator, &name);
                let data = bar.accesskit_node().data();
                assert_eq!(
                    data.numeric_value(),
                    Some(f64::from(u8::try_from(expected).unwrap()))
                );
                let visible = data
                    .value()
                    .unwrap()
                    .replace(['\u{2068}', '\u{2069}', ' '], "");
                assert!(visible.ends_with(&format!("{expected}%")), "{visible}");
            }
        }
    }

    #[test]
    fn waiting_and_cancelling_keep_one_named_status_without_a_percentage() {
        let texts = Texts::new(Language::German);
        let name = texts.get(T::RunningTitle);
        let mut host = Harness::builder().build_ui_state(
            |ui, cancelling: &mut bool| {
                Status::records(&texts, T::Progress, 0, 0, T::RunningTitle).window(
                    ui,
                    &texts,
                    &name,
                    *cancelling,
                );
            },
            false,
        );
        for cancelling in [false, true] {
            *host.state_mut() = cancelling;
            host.run();
            let status = host.get_by_role_and_label(Role::Status, &name);
            let data = status.accesskit_node().data();
            assert_eq!(data.numeric_value(), None);
            let label = if cancelling {
                texts.get(T::Cancelling)
            } else {
                name.clone()
            };
            assert_eq!(data.value(), Some(label.as_str()));
            assert_eq!(
                host.query_by_role_and_label(Role::Button, &texts.get(T::Cancel))
                    .is_none(),
                cancelling
            );
        }
    }
}
