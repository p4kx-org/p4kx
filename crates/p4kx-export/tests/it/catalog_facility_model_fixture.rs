// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::Case;

pub(super) const fn uses_model(case: Case) -> bool {
    matches!(
        case,
        Case::HelperFrame
            | Case::HelperAtOrigin
            | Case::MissingHelper
            | Case::AmbiguousHelper
            | Case::AmbiguousModel
    )
}

pub(super) fn helper_model(case: Case) -> p4kx_testkit::TestModel {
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
        Case::HelperAtOrigin => {
            nodes.push(node("Fixture_Room_Bone", Some(0), [-5.0, 0.0, 0.0], 2));
        }
        _ => {}
    }
    if matches!(case, Case::AmbiguousHelper) {
        nodes.push(node("fixture_room_bone", Some(0), [0.0, 9.0, 0.0], 2));
    }
    TestModel::cube().with_nodes(nodes)
}
