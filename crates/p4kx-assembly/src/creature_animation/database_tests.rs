// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::sync::atomic::{AtomicUsize, Ordering};

use p4kx_extraction::{EntryOrigin, EvidenceMode};
use p4kx_model::MaterialStatus;

use super::{Clips, DatabaseProblem, MAX_DATABASES, MAX_NAMES};
use crate::{ModelFailure, ModelProvider, ProvidedModel};

#[derive(Default)]
struct Files {
    documents: Vec<(String, String)>,
    observed: AtomicUsize,
}

fn files(list: &[(&str, &str)]) -> Files {
    Files {
        documents: list
            .iter()
            .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
            .collect(),
        ..Files::default()
    }
}

impl ModelProvider for Files {
    fn model(&self, _: &str, _: u32) -> Result<ProvidedModel, ModelFailure> {
        Err(ModelFailure::Missing)
    }

    fn library(&self, _: &str, _: &str) -> MaterialStatus {
        MaterialStatus::Unnamed
    }

    fn file(&self, path: &str, _: u64) -> Result<Vec<u8>, ModelFailure> {
        self.documents
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(path))
            .map(|(_, text)| text.as_bytes().to_vec())
            .ok_or(ModelFailure::Missing)
    }

    fn file_observed(
        &self,
        path: &str,
        limit: u64,
    ) -> (Option<EntryOrigin>, Result<Vec<u8>, ModelFailure>) {
        self.observed.fetch_add(1, Ordering::Relaxed);
        (None, self.file(path, limit))
    }
}

const ROOT: &str = r#"<AnimDB>
    <SubADBs><SubADB File="Animations/sub.adb"/><SubADB File="animations\gone.adb"/></SubADBs>
    <FragmentList>
      <Idle><Fragment><AnimLayer><Animation name="idle_01"/></AnimLayer></Fragment>
            <Fragment><AnimLayer><Animation name="IDLE_01"/><Animation name="walk"/></AnimLayer></Fragment></Idle>
    </FragmentList></AnimDB>"#;

#[test]
fn names_are_listed_once_in_order_of_use_with_those_of_nested_databases_after() {
    let files = files(&[
        ("a.adb", ROOT),
        (
            "Animations/sub.adb",
            r#"<AnimDB><FragmentList><X><Fragment><AnimLayer><Animation name="walk"/><Animation name="roar"/></AnimLayer></Fragment></X></FragmentList></AnimDB>"#,
        ),
    ]);

    let values = super::clips(&files, EvidenceMode::ValuesOnly, "a.adb").expect("values");
    assert_eq!(
        files.observed.load(Ordering::Relaxed),
        0,
        "no observed reads"
    );
    let clips = super::clips(&files, EvidenceMode::Checked, "a.adb").expect("clips");
    assert_eq!(
        files.observed.load(Ordering::Relaxed),
        3,
        "root and both nested reads"
    );
    assert_eq!(
        values, clips,
        "names, deduplication and missing nested databases"
    );

    assert_eq!(clips.names, ["idle_01", "walk", "roar"]);
    assert_eq!(clips.unread.len(), 1);
    assert_eq!(clips.unread[0].0, "animations\\gone.adb");
    assert_eq!(clips.truncated, Vec::<String>::new());
}

#[test]
fn a_database_that_names_itself_is_read_once() {
    let files = files(&[(
        "a.adb",
        r#"<AnimDB><SubADBs><SubADB File="A.adb"/></SubADBs></AnimDB>"#,
    )]);

    let clips = super::clips(&files, EvidenceMode::Checked, "a.adb").expect("clips");

    assert_eq!(clips, Clips::default());
}

#[test]
fn two_databases_that_name_each_other_are_each_read_once() {
    let files = files(&[
        (
            "a.adb",
            r#"<AnimDB><SubADBs><SubADB File="b.adb"/></SubADBs><X><Animation name="one"/></X></AnimDB>"#,
        ),
        (
            "b.adb",
            r#"<AnimDB><SubADBs><SubADB File="a.adb"/></SubADBs><X><Animation name="two"/></X></AnimDB>"#,
        ),
    ]);

    let clips = super::clips(&files, EvidenceMode::Checked, "a.adb").expect("clips");

    assert_eq!(clips.names, ["one", "two"]);
    assert_eq!(clips.unread, []);
    assert_eq!(clips.truncated, Vec::<String>::new());
}

#[test]
fn databases_beyond_the_limit_are_left_out_and_reported() {
    let nested: Vec<String> = (0..=MAX_DATABASES)
        .map(|at| format!(r#"<SubADB File="sub{at}.adb"/>"#))
        .collect();
    let root = format!("<AnimDB><SubADBs>{}</SubADBs></AnimDB>", nested.concat());
    let files = files(&[("a.adb", &root)]);

    let clips = super::clips(&files, EvidenceMode::Checked, "a.adb").expect("clips");

    assert_eq!(
        clips.unread.len(),
        MAX_DATABASES - 1,
        "the root is read too"
    );
    assert_eq!(clips.truncated.len(), 1, "{:?}", clips.truncated);
    assert!(clips.truncated[0].contains("animation databases"));
}

#[test]
fn names_beyond_the_limit_are_left_out_and_reported() {
    let names: Vec<String> = (0..=MAX_NAMES)
        .map(|at| format!(r#"<Animation name="clip{at}"/>"#))
        .collect();
    let root = format!("<AnimDB><X>{}</X></AnimDB>", names.concat());
    let files = files(&[("a.adb", &root)]);

    let clips = super::clips(&files, EvidenceMode::Checked, "a.adb").expect("clips");

    assert_eq!(clips.names.len(), MAX_NAMES);
    assert_eq!(clips.truncated.len(), 1, "{:?}", clips.truncated);
    assert!(clips.truncated[0].contains("animation names"));
}

#[test]
fn a_missing_or_unreadable_root_database_is_a_problem() {
    let files = files(&[("bad.adb", "not xml")]);

    assert_eq!(
        super::clips(&files, EvidenceMode::Checked, "none.adb").expect_err("missing"),
        DatabaseProblem::Missing
    );
    assert!(matches!(
        super::clips(&files, EvidenceMode::Checked, "bad.adb").expect_err("unreadable"),
        DatabaseProblem::Unreadable(_)
    ));
}
