// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashSet;

use p4kx_assembly::IssueKind;

/// Counts notices for a visible assembly, grouping repeated material library failures by reason.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Notices {
    pub(crate) total: usize,
    pub(crate) omissions: usize,
    pub(crate) material_reports: usize,
    pub(crate) material_reasons: usize,
}

impl Notices {
    pub(super) fn count<'a>(kinds: impl Iterator<Item = &'a IssueKind>) -> Self {
        let mut counts = Self::default();
        let mut reasons = HashSet::new();
        for kind in kinds {
            counts.total += 1;
            counts.omissions += usize::from(kind.skips());
            if let IssueKind::MaterialLibrary { reason } = kind {
                counts.material_reports += 1;
                reasons.insert(reason);
            }
        }
        counts.material_reasons = reasons.len();
        counts
    }
}

#[cfg(test)]
mod tests {
    use p4kx_assembly::IssueKind;

    use super::Notices;

    #[test]
    fn repeated_material_reports_are_not_omissions() {
        let missing = IssueKind::GeometryMissing {
            path: "panel.cgf".into(),
        };
        let library = IssueKind::MaterialLibrary {
            reason: "a.mtl".into(),
        };
        let layer = IssueKind::MaterialLibrary {
            reason: "b.mtl".into(),
        };
        let notices = Notices::count([&missing, &library, &layer, &library].into_iter());
        assert_eq!(
            notices,
            Notices {
                total: 4,
                omissions: 1,
                material_reports: 3,
                material_reasons: 2
            }
        );
    }
}
