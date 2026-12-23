// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Integration tests of `p4kx-character`, built as one test binary.

use p4kx_character::{Chf, ChfError};

mod chf;
mod diff;
mod diff_origins;
mod face_pose;
mod json;
mod limits;
mod logic_deltas;
mod named_json;
mod named_json_origins;
mod rig;
mod rig_blend;
mod rig_limits;
mod round_trip;
mod skin_blendshapes;
mod tail;

fn readers(bytes: &[u8]) -> [Result<(), ChfError>; 3] {
    [
        Chf::read(bytes).map(drop),
        Chf::read_character(bytes).map(drop),
        Chf::inspect(bytes).map(drop),
    ]
}
