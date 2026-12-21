// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Vehicle appearance and model bindings for Javelin assemblies.

use crate::entities;
use crate::flatten::UnresolvedPort;
use crate::geometry_choice::GeometryChoice;
use crate::spec::{EntitySpec, LoadoutSpec, TargetSpec};
use crate::walk::Walk;
use crate::{
    Attachment, Issue, IssueKind, LoadoutClassName, LoadoutError, LoadoutResolver, MountDiagnostic,
    ObjectContainerRef, Part, PortNode,
};

/// Keeps the exterior light rig unique when the vehicle also declares its physical name.
pub(crate) fn exterior_lights(
    requested: &str,
    declared: &[ObjectContainerRef],
) -> Option<&'static str> {
    const RIG: &str = "objectcontainers/ships/aegs/javelin/javelin_ext_lights.socpak";
    if !requested.eq_ignore_ascii_case("objectcontainers/ships/aegs/javelin/base_ext_lights.socpak")
        || declared
            .iter()
            .any(|reference| reference.file().eq_ignore_ascii_case(RIG))
    {
        return None;
    }
    Some(RIG)
}

/// The copilot console numbers the HUD helper at the pilot console's display offset.
pub(crate) fn copilot_hud(owner: &Part, port: &str, helper: &str) -> Option<&'static str> {
    (owner.class_name() == "AEGS_Javelin_SCItem_Dashboard_CoPilot"
        && port == "Display_HUD" && helper == "UI_Helper"
        && owner.geometry().is_some_and(|path| path.eq_ignore_ascii_case(
            "objects/spaceships/ships/aegs/idris_frigate/interior/bridge/aegs_idris_dashboard_copilot.cga"
        )))
        .then_some("UI_Helper001")
}

const TURRET: &str = "AEGS_Javelin_Side_Turret";
const TURRET_STEM: &str = "Objects/Spaceships/Turrets/AEGS/Javelin/Side/aegs_jav_side_turret";
const PORTS: [&str; 6] = [
    "hardpoint_gimbal_left",
    "hardpoint_gimbal_right",
    "hardpoint_weapon_left",
    "hardpoint_weapon_right",
    "hardpoint_interior",
    "radar_helper",
];

const GATLING: &str = "APAR_BallisticGatling_S4";
const GUN_MODEL: &str =
    r"Objects\Spaceships\Weapons\APAR\APAR_BallisticGatling_S4\APAR_BallisticGatling_S4.cga";

const ACCESS_MODEL: &str =
    "objects/spaceships/ships/aegs/idris_frigate/exteriors/aegs_idris_scitem_seataccess_pilot.cga";

enum Model {
    BridgeAccess,
    Turret(&'static str),
    Gatling,
}

impl Model {
    const fn base(&self) -> &'static str {
        match self {
            Self::BridgeAccess => "AEGS_Javelin_SeatAccess_Pilot",
            Self::Turret(_) => TURRET,
            Self::Gatling => GATLING,
        }
    }

    fn accepts(&self, spec: &EntitySpec) -> bool {
        let Some(model) = &spec.geometry else {
            return false;
        };
        match self {
            Self::BridgeAccess => {
                spec.classification.item_type_text() == "SeatAccess"
                    && spec.size == Some(1)
                    && spec.ports.is_empty()
                    && model.path().eq_ignore_ascii_case(ACCESS_MODEL)
            }
            Self::Gatling => model.path().eq_ignore_ascii_case(GUN_MODEL),
            Self::Turret(_) => {
                PORTS.iter().all(|key| spec.port_index.contains_key(*key))
                    && model
                        .path()
                        .eq_ignore_ascii_case(&format!("{TURRET_STEM}.cga"))
            }
        }
    }
}

struct Station {
    class: &'static str,
    model: Model,
}

fn bridge_access(port: &str) -> Option<Station> {
    let class = match port {
        "hardpoint_seataccess_copilot" => "AEGS_Javelin_SeatAccess_CoPilot",
        "hardpoint_seataccess_captain" => "AEGS_Javelin_SeatAccess_Captain",
        "hardpoint_seataccess_dashboard_captain" => "AEGS_Javelin_SeatAccess_Dashboard_Captain",
        "hardpoint_seataccess_mid_left" => "AEGS_Javelin_SeatAccess_Mid_Left",
        "hardpoint_seataccess_mid_right" => "AEGS_Javelin_SeatAccess_Mid_Right",
        _ => return None,
    };
    Some(Station {
        class,
        model: Model::BridgeAccess,
    })
}

fn station(owner: &str, port: &str, requested: &str) -> Option<Station> {
    if owner == TURRET && matches!(port, "hardpoint_gimbal_left" | "hardpoint_gimbal_right") {
        let class = [
            "APAR_BallisticGatling_S4_CapitalShip",
            "APAR_BallisticGatling_S4_test_inf_ammo",
        ]
        .into_iter()
        .find(|class| *class == requested)?;
        return Some(Station {
            class,
            model: Model::Gatling,
        });
    }
    if !matches!(
        owner,
        "AEGS_Javelin" | "AEGS_Javelin_PU_AI_UEE" | "AEGS_Javelin_PU_AI_UEE_FleetWeek"
    ) {
        return None;
    }
    let station = match port {
        "hardpoint_turret_front_left_upper" | "hardpoint_turret_front_right_upper" => Station {
            class: "AEGS_Javelin_Side_Turret_Front",
            model: Model::Turret(""),
        },
        "hardpoint_turret_centre_left_upper" | "hardpoint_turret_centre_right_upper" => Station {
            class: "AEGS_Javelin_Side_Turret_Middle",
            model: Model::Turret("_middle"),
        },
        "hardpoint_turret_rear_left_upper" | "hardpoint_turret_rear_right_upper" => Station {
            class: "AEGS_Javelin_Side_Turret_Rear",
            model: Model::Turret("_rear"),
        },
        _ => bridge_access(port)?,
    };
    (station.class == requested).then_some(station)
}

impl LoadoutResolver<'_> {
    pub(crate) fn resolve_javelin_station(
        &mut self,
        owner: &str,
        port: &mut PortNode,
        loadout: Option<&LoadoutSpec>,
        walk: &mut Walk,
    ) {
        let Attachment::Unresolved(missing) = port.attachment() else {
            return;
        };
        let LoadoutError::UnknownClass { name } = missing.error() else {
            return;
        };
        if !self.captures_vehicle_appearance() {
            return;
        }
        let owner = entities::class_name_of(owner).unwrap_or(owner);
        let Some(mount) = station(owner, port.name(), name) else {
            return;
        };
        let base = mount.model.base();
        let [record] = self.entities.class_candidates(base) else {
            return;
        };
        let record = *record;
        let result = self.spec_record(&record);
        let Ok(spec) = result.as_ref() else { return };
        if !mount.model.accepts(spec) {
            return;
        }
        let target = TargetSpec::ClassName(LoadoutClassName::unbound(base));
        let Attachment::Entity(mut child) = self.attach(&target, loadout, None, walk, &[], None)
        else {
            return;
        };
        let Some(geometry) = child.geometry.as_mut() else {
            return;
        };
        if let Model::Turret(suffix) = mount.model
            && !suffix.is_empty()
        {
            geometry.override_model(format!("{TURRET_STEM}{suffix}.cga"));
        }
        child.choice = GeometryChoice::VehicleAlias(mount.class);
        port.attachment = Attachment::Entity(child);
    }
}

fn interior_mesh(part: &Part, level: u32) -> Option<&str> {
    if part.class_name() != TURRET || part.is_hidden() {
        return None;
    }
    let model = part.model()?;
    let lod = model.lods.iter().find(|lod| lod.level == level)?;
    lod.meshes.iter().find_map(|mesh| {
        let node = &model.nodes.get(mesh.node)?.name;
        (mesh.indices.len() >= 3
            && matches!(
                node.as_str(),
                "turt_interior" | "turt_mid_interior" | "turt_rear_interior"
            ))
        .then_some(node.as_str())
    })
}

pub(crate) fn note_interiors(
    unresolved: &[UnresolvedPort<'_>],
    parts: &[Part],
    level: u32,
    issues: &mut [Issue],
) {
    for missing in unresolved {
        if missing.port != "hardpoint_interior" {
            continue;
        }
        let Some(issue) = issues.get_mut(missing.issue) else {
            continue;
        };
        let IssueKind::Unresolved(LoadoutError::UnknownClass { name }) = &issue.kind else {
            continue;
        };
        if name != "AEGS_Javelin_Side_Turret_Interior" {
            continue;
        }
        if let Some(node) = parts
            .get(missing.owner)
            .and_then(|part| interior_mesh(part, level))
        {
            issue.kind = MountDiagnostic::IntegratedGeometry {
                node: node.to_owned(),
            }
            .into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Model, TURRET, station};

    #[test]
    fn stations_require_the_exact_hull_port_and_class() {
        let port = "hardpoint_turret_centre_right_upper";
        let class = "AEGS_Javelin_Side_Turret_Middle";
        assert!(matches!(
            station("AEGS_Javelin", port, class).map(|s| s.model),
            Some(Model::Turret("_middle"))
        ));
        assert!(station("AEGS_Idris_M", port, class).is_none());
        assert!(station("AEGS_Javelin", "hardpoint_turret_rear_right_upper", class).is_none());
        assert!(
            station(
                "AEGS_Javelin",
                port,
                "AEGS_Javelin_Side_Turret_Middle_Invulnerable"
            )
            .is_none()
        );
    }

    #[test]
    fn bridge_access_is_bound_to_the_requested_station() {
        let class = "AEGS_Javelin_SeatAccess_CoPilot";
        let port = "hardpoint_seataccess_copilot";
        assert!(matches!(
            station("AEGS_Javelin", port, class).map(|s| s.model),
            Some(Model::BridgeAccess)
        ));
        assert!(station("AEGS_Idris_M", port, class).is_none());
        assert!(station("AEGS_Javelin", "hardpoint_seataccess_captain", class).is_none());
        assert!(
            station(
                "AEGS_Javelin",
                port,
                "AEGS_Javelin_SeatAccess_CoPilot_Blocked"
            )
            .is_none()
        );
    }

    #[test]
    fn gun_aliases_are_local_to_the_two_gimbals() {
        let class = "APAR_BallisticGatling_S4_CapitalShip";
        let port = "hardpoint_gimbal_left";
        assert!(matches!(
            station(TURRET, port, class).map(|s| s.model),
            Some(Model::Gatling)
        ));
        assert!(station("AEGS_Javelin", port, class).is_none());
        assert!(station(TURRET, "hardpoint_weapon_left", class).is_none());
        assert!(station(TURRET, port, "APAR_BallisticGatling_S4_LowPoly").is_none());
    }
}
