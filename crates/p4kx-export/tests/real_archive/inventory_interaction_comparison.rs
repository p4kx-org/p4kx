// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::StructValue;
use serde_json::Value;

use crate::real_archive_item_components::cell;

use super::fields::{Fields, Target};
use super::{INTERACTABLE, MACHINE, TestResult};

#[derive(Default)]
pub(super) struct Counts {
    pub(super) components: usize,
    pub(super) condition_members: usize,
    pub(super) action_tasks: usize,
    pub(super) action_members: usize,
    pub(super) modifier_payloads: usize,
    pub(super) instances: usize,
}

pub(super) struct Comparison {
    pub(super) fields: Fields,
    pub(super) counts: Counts,
}

impl Comparison {
    pub(super) fn component(&mut self, original: &StructValue<'_>, row: &Value) -> TestResult {
        let data = Unit::new(original, row, self.fields);
        match original.type_name() {
            INTERACTABLE if row["kind"] == "interactable" => {
                data.owned("Interactable", "interactable", |data| {
                    self.interactable(data)
                })?;
            }
            MACHINE if row["kind"] == "stateMachine" => {
                data.units("StateTypes", "stateTypes", |data| self.state_type(data))?;
            }
            _ => return Err("original interaction component kind differs".into()),
        }
        self.counts.components += 1;
        Ok(())
    }

    fn interactable(&mut self, data: Unit<'_, '_>) -> TestResult {
        data.units("SharedInteractions", "sharedInteractions", |data| {
            self.shared(data)
        })?;
        data.units("InteractionPoints", "interactionPoints", |data| {
            self.point(data)
        })?;
        for (array, properties) in [
            (
                "interactionTasks",
                &[
                    ("interaction", "interaction"),
                    ("triggerType", "triggerType"),
                ][..],
            ),
            ("actionHandlerTasks", &[("actionType", "actionType")][..]),
            (
                "itemActionTasks",
                &[("itemActionType", "itemActionType")][..],
            ),
        ] {
            data.units(array, array, |data| {
                data.scalars(properties)?;
                self.counts.action_members += data.members(properties)?;
                self.counts.action_tasks += 1;
                Ok(())
            })?;
        }
        Ok(())
    }

    fn shared(&mut self, data: Unit<'_, '_>) -> TestResult {
        data.scalars(&[
            ("Name", "name"),
            ("DisplayType", "displayType"),
            ("GenericCursor", "genericCursor"),
            ("FocusModeOnly", "focusModeOnly"),
            ("Sendable", "sendable"),
            ("Linkable", "linkable"),
            ("LockedByLinks", "lockedByLinks"),
            ("RequiresAuthorizedUser", "requiresAuthorizedUser"),
            ("available", "available"),
            (
                "InheritsConditionDisplaysThroughLinks",
                "inheritsConditionDisplaysThroughLinks",
            ),
        ])?;
        data.locale("DisplayName", "displayName")?;
        data.links("QueryTags", "queryTags", Target::Record)?;
        for (source, output) in [
            ("RoomTag", "roomTag"),
            ("UsableTag", "usableTag"),
            ("LinkingTag", "linkingTag"),
        ] {
            data.link(source, output, Target::Record)?;
        }
        data.owned("conditionList", "conditionList", |conditions| {
            conditions.links("presetList", "presetList", Target::Record)?;
            for key in ["conditionParams", "conditionToHideParams"] {
                conditions.units(key, key, |parameter| {
                    self.counts.condition_members += parameter.members(&[])?;
                    Ok(())
                })?;
            }
            Ok(())
        })
    }

    fn point(&mut self, data: Unit<'_, '_>) -> TestResult {
        data.scalars(&[("HelperName", "helperName")])?;
        data.links("Tags", "tags", Target::Record)?;
        data.units("Interactions", "interactions", |link| {
            self.counts.instances += link.link("Interaction", "interaction", Target::Weak)?;
            link.locale("DisplayName", "displayName")?;
            link.scalars(&[("IsPrimary", "isPrimary")])
        })?;
        data.units(
            "InteractionPointModifiers",
            "interactionPointModifiers",
            |modifier| {
                self.counts.modifier_payloads += modifier.members(&[])?;
                Ok(())
            },
        )
    }

    fn state_type(&mut self, data: Unit<'_, '_>) -> TestResult {
        data.scalars(&[
            ("StateTypeName", "stateTypeName"),
            ("bindingsMethod", "bindingsMethod"),
            ("asopReset", "asopReset"),
            ("networkAuthority", "networkAuthority"),
        ])?;
        self.counts.instances += data.link("DefaultState", "defaultState", Target::Weak)?;
        data.units("States", "states", |data| self.state(data))?;
        data.units("StateModifiers", "stateModifiers", |data| {
            self.state_modifier(data)
        })
    }

    fn state(&mut self, state: Unit<'_, '_>) -> TestResult {
        state.scalars(&[("StateName", "stateName")])?;
        state.units("Interactions", "interactions", |transition| {
            self.counts.instances += transition.link("Interaction", "interaction", Target::Weak)?;
            self.counts.instances += transition.link("NextState", "nextState", Target::Weak)?;
            Ok(())
        })?;
        state.owned("StateAutoChange", "stateAutoChange", |change| {
            self.counts.instances += change.link("NextState", "nextState", Target::Weak)?;
            change.scalars(&[
                ("Delay", "delay"),
                ("RunWhenStreamedOut", "runWhenStreamedOut"),
            ])
        })?;
        self.counts.instances +=
            state.links("interactionPoints", "interactionPoints", Target::Weak)?;
        Ok(())
    }

    fn state_modifier(&mut self, data: Unit<'_, '_>) -> TestResult {
        let (kind, links) = modifier_properties(data.original.type_name());
        if data.row["kind"] != kind {
            return Err("original interaction state modifier kind differs".into());
        }
        let mut instances = 0;
        for (source, output) in links {
            instances += data.link(source, output, Target::Weak)?;
        }
        self.counts.instances += instances;
        self.counts.modifier_payloads += instances + data.members(links)?;
        Ok(())
    }
}

pub(super) fn modifier_properties(
    source_type: &str,
) -> (&'static str, &'static [(&'static str, &'static str)]) {
    match source_type {
        "CargoOccupancyStateModifier" => (
            "cargoOccupancy",
            &[
                ("cargoVacant", "cargoVacant"),
                ("cargoStored", "cargoStored"),
            ],
        ),
        "SHackableStateModifier" => (
            "hacking",
            &[
                ("onHackingErrorState", "onHackingErrorState"),
                ("onHackingResetState", "onHackingResetState"),
                ("onHackingSuccessState", "onHackingSuccessState"),
            ],
        ),
        _ => ("original", &[]),
    }
}

#[derive(Clone, Copy)]
struct Unit<'read, 'source> {
    original: &'read StructValue<'source>,
    row: &'read Value,
    fields: Fields,
}

impl<'read, 'source> Unit<'read, 'source> {
    const fn new(original: &'read StructValue<'source>, row: &'read Value, fields: Fields) -> Self {
        Self {
            original,
            row,
            fields,
        }
    }

    fn scalars(self, properties: &[(&str, &str)]) -> TestResult {
        for (source, output) in properties {
            self.fields
                .scalar(self.original.field(source), cell(self.row, output)?)?;
        }
        Ok(())
    }

    fn owned(
        self,
        source: &str,
        output: &str,
        compare: impl FnOnce(Unit<'_, '_>) -> TestResult,
    ) -> TestResult {
        self.fields.owned(
            self.original.field(source),
            cell(self.row, output)?,
            |raw, output| compare(Unit::new(raw, output, self.fields)),
        )
    }

    fn units(
        self,
        source: &str,
        output: &str,
        mut compare: impl FnMut(Unit<'_, '_>) -> TestResult,
    ) -> TestResult {
        self.fields.units(
            self.original.field(source),
            cell(self.row, output)?,
            |raw, output| compare(Unit::new(raw, output, self.fields)),
        )
    }

    fn link(self, source: &str, output: &str, target: Target) -> TestResult<usize> {
        self.fields
            .link(self.original.field(source), cell(self.row, output)?, target)
    }

    fn links(self, source: &str, output: &str, target: Target) -> TestResult<usize> {
        self.fields
            .links(self.original.field(source), cell(self.row, output)?, target)
    }

    fn locale(self, source: &str, output: &str) -> TestResult {
        self.fields
            .locale_reference(self.original.field(source), cell(self.row, output)?)
    }

    fn members(self, properties: &[(&str, &str)]) -> TestResult<usize> {
        self.fields.members(self.original, self.row, properties)
    }
}
