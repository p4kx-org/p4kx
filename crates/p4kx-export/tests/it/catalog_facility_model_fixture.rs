// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{ArchiveBuilder, TestEntry};

use super::{Case, MODEL};

pub(super) const fn uses_model(case: Case) -> bool {
    matches!(
        case,
        Case::HelperFrame
            | Case::HelperAtOrigin
            | Case::HelperRepeatsRotation
            | Case::MissingHelper
            | Case::AmbiguousHelper
            | Case::AmbiguousModel
    )
}

fn helper_model(case: Case) -> p4kx_testkit::TestModel {
    use p4kx_testkit::{TestModel, TestNode};

    let node = |name: &str, parent, translation: [f32; 3], kind| TestNode {
        name: name.to_owned(),
        parent,
        local: [
            [1.0, 0.0, 0.0, translation[0]],
            [0.0, 1.0, 0.0, translation[1]],
            [0.0, 0.0, 1.0, translation[2]],
        ],
        kind,
    };
    let mut nodes = vec![
        node("hull", None, [5.0, 0.0, 0.0], 2),
        node("hull_mesh", Some(0), [0.0; 3], 0),
    ];
    match case {
        Case::HelperFrame | Case::AmbiguousHelper => {
            nodes.push(node("Fixture_Room_Bone", Some(0), [0.0, 7.0, 0.0], 2));
        }
        Case::HelperAtOrigin | Case::HelperRepeatsRotation => {
            let mut helper = node("Fixture_Room_Bone", Some(0), [-5.0, 0.0, 0.0], 2);
            if matches!(case, Case::HelperRepeatsRotation) {
                helper.local[1] = [0.0, -0.315_433_9, 0.948_947_55, 0.0];
                helper.local[2] = [0.0, -0.948_947_55, -0.315_433_9, 0.0];
            }
            nodes.push(helper);
        }
        _ => {}
    }
    if matches!(case, Case::AmbiguousHelper) {
        nodes.push(node("fixture_room_bone", Some(0), [0.0, 9.0, 0.0], 2));
    }
    TestModel::cube().with_nodes(nodes)
}

pub(super) fn model_entries(mut archive: ArchiveBuilder, case: Case) -> ArchiveBuilder {
    if uses_model(case) {
        let model = helper_model(case);
        archive = archive
            .entry(TestEntry::stored(format!("Data/{MODEL}"), model.cgf()).encrypted())
            .entry(TestEntry::stored(
                "Data/Objects/Fixture/room_hull.cgfm",
                model.cgfm(),
            ));
    }
    if matches!(case, Case::AmbiguousModel) {
        archive = archive.entry(TestEntry::stored(
            format!("Data/{}", MODEL.to_ascii_uppercase()),
            b"second physical entry at the selected path",
        ));
    }
    archive
}
