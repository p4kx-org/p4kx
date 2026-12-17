// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

pub(super) const MOUNTS: &[&str] = &[
    "Base_Strut_Right",
    "Base_Strut_Left",
    "Piston_Base_Front_Right",
    "Piston_Base_Front_Left",
    "Pivot_Base_Front_Right",
    "Piston_Pivot_Front_Left",
    "Piston_Base_Rear_Right",
    "Piston_Base_Rear_Left",
    "Piston_Pivot_Rear_Right",
    "Piston_Pivot_Rear_Left",
    "Vtol_Platform_Right",
    "Vtol_Platform_Left",
    "Vtol_Rear_Right",
    "Vtol_Rear_Left",
];

pub(super) struct ArgoShells {
    mole: Vec<&'static str>,
    moth: Vec<&'static str>,
}

impl ArgoShells {
    pub(super) fn new() -> Self {
        Self {
            mole: [MOUNTS, &["Front", "Front_Top", "Rear", "Front_Bot"]].concat(),
            moth: [MOUNTS, &["Front_Bot"]].concat(),
        }
    }

    pub(super) fn cases(&self) -> [(&'static str, u32, &[&'static str]); 4] {
        [
            ("ARGO_MOLE", 3, &self.mole),
            ("ARGO_MOLE_BTALA", 3, &self.mole),
            ("ARGO_MOLE_Teach", 3, &self.mole),
            ("ARGO_MOTH", 3, &self.moth),
        ]
    }
}
