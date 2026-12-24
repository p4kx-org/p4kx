// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Read policies for each Starmap descriptor consumer.

use p4kx_extraction::EvidenceMode;

/// The placement details needed by the consumer of the descriptor walk.
#[derive(Clone, Copy)]
pub(crate) enum DescriptorScope {
    Catalog {
        jump_endpoints: bool,
    },
    ContainerPlacements,
    ContainerRows,
    LocationPlacements,
    ShopNames(EvidenceMode),
    Harvest {
        read_presets: bool,
        evidence: EvidenceMode,
    },
    OpenedContainers,
    LootPlacements,
}

impl DescriptorScope {
    pub(crate) const fn placement_evidence(self) -> EvidenceMode {
        match self {
            Self::Harvest { evidence, .. } | Self::ShopNames(evidence) => evidence,
            _ => EvidenceMode::Checked,
        }
    }

    pub(super) const fn captures_loot_survey(self) -> bool {
        matches!(self, Self::LootPlacements)
    }

    pub(super) const fn reads_location_declarations(self) -> bool {
        matches!(
            self,
            Self::Catalog { .. }
                | Self::LocationPlacements
                | Self::ShopNames(EvidenceMode::Checked)
        )
    }

    pub(super) const fn reads_location_companions(self) -> bool {
        matches!(self, Self::Catalog { .. } | Self::LocationPlacements)
    }

    pub(super) const fn resolves_placements(self) -> bool {
        !matches!(
            self,
            Self::Harvest { .. } | Self::ShopNames(EvidenceMode::ValuesOnly)
        )
    }

    pub(super) const fn reads_location_physics(self) -> bool {
        matches!(self, Self::Catalog { .. } | Self::ContainerPlacements)
    }

    pub(super) const fn reads_jump_endpoints(self) -> bool {
        matches!(
            self,
            Self::Catalog {
                jump_endpoints: true
            }
        )
    }
}
