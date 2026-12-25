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
    ContainerPlacements(EvidenceMode),
    ContainerRows(EvidenceMode),
    LocationPlacements(EvidenceMode),
    LocationRows(EvidenceMode),
    ShopNames(EvidenceMode),
    JumpInventory(EvidenceMode),
    Harvest {
        read_presets: bool,
        evidence: EvidenceMode,
    },
    OpenedContainers,
    ObjectValues,
    LootPlacements,
}

impl DescriptorScope {
    pub(crate) const fn placement_evidence(self) -> EvidenceMode {
        match self {
            Self::ObjectValues => EvidenceMode::ValuesOnly,
            Self::Harvest { evidence, .. }
            | Self::ShopNames(evidence)
            | Self::JumpInventory(evidence)
            | Self::ContainerPlacements(evidence)
            | Self::ContainerRows(evidence)
            | Self::LocationPlacements(evidence)
            | Self::LocationRows(evidence) => evidence,
            _ => EvidenceMode::Checked,
        }
    }

    pub(crate) const fn entry_evidence(self) -> EvidenceMode {
        match self {
            Self::ObjectValues => EvidenceMode::ValuesOnly,
            Self::ContainerPlacements(mode)
            | Self::ContainerRows(mode)
            | Self::JumpInventory(mode)
            | Self::LocationPlacements(mode)
            | Self::LocationRows(mode) => mode,
            _ => EvidenceMode::Checked,
        }
    }

    pub(super) const fn captures_loot_survey(self) -> bool {
        matches!(self, Self::LootPlacements)
    }

    pub(super) const fn checks_missing_without_origins(self) -> bool {
        matches!(
            self,
            Self::ShopNames(EvidenceMode::ValuesOnly) | Self::ObjectValues
        )
    }

    pub(super) const fn reads_location_declarations(self) -> bool {
        matches!(
            self,
            Self::Catalog { .. }
                | Self::JumpInventory(EvidenceMode::Checked)
                | Self::LocationPlacements(_)
                | Self::LocationRows(_)
                | Self::ShopNames(EvidenceMode::Checked)
        )
    }

    pub(super) const fn reads_location_companions(self) -> bool {
        matches!(
            self,
            Self::Catalog { .. }
                | Self::JumpInventory(EvidenceMode::Checked)
                | Self::LocationPlacements(_)
                | Self::LocationRows(_)
        )
    }

    pub(super) const fn resolves_placements(self) -> bool {
        !matches!(
            self,
            Self::Harvest { .. } | Self::JumpInventory(EvidenceMode::ValuesOnly)
        ) && !self.checks_missing_without_origins()
    }

    pub(super) const fn reads_location_physics(self) -> bool {
        matches!(
            self,
            Self::Catalog { .. }
                | Self::JumpInventory(EvidenceMode::Checked)
                | Self::ContainerPlacements(_)
                | Self::LocationRows(_)
        )
    }

    pub(crate) const fn reads_jump_endpoints(self) -> bool {
        matches!(
            self,
            Self::Catalog {
                jump_endpoints: true
            } | Self::JumpInventory(_)
        )
    }
}
