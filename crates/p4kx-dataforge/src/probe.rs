// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::build::{element_bytes, pointer, words};
use crate::dataforge::out_of_range;
use crate::{DataForge, DataForgeError, DataType, Record, Struct, TreeBuilder, ValueKind};

/// Tests a Record's strong pointer array for exact struct types without building the tree.
#[derive(Debug, Clone)]
pub struct PointerProbe<'f> {
    field: &'f str,
    struct_indices: Box<[u32]>,
    validation: Validation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Validation {
    Populated,
    MatchingTargets,
    AllTargets,
}

impl<'f> DataForge<'f> {
    /// Returns a probe for Records whose array field `field` of strong pointers holds an
    /// instance of a struct named `struct_name`, or `None` when no struct of that name has an
    /// instance: then no Record can match and the probe is not needed.
    #[must_use]
    pub fn pointer_probe(&'f self, field: &'f str, struct_name: &str) -> Option<PointerProbe<'f>> {
        let named: Vec<_> = self
            .structs()
            .filter(|structure| structure.name().is_ok_and(|name| name == struct_name))
            .collect();
        if named
            .iter()
            .all(|structure| structure.instance_count() == 0)
        {
            return None;
        }
        Some(PointerProbe {
            field,
            struct_indices: named.iter().map(Struct::index).collect(),
            validation: Validation::Populated,
        })
    }

    /// Returns an exact-name probe that validates each reached strong-pointer slot.
    ///
    /// The probe includes unclassifiable declarations and exact types without instances. It
    /// returns `None` when readable metadata proves there is no possible matching declaration.
    #[must_use]
    pub fn strict_pointer_probe(
        &'f self,
        field: &'f str,
        struct_name: &str,
    ) -> Option<PointerProbe<'f>> {
        let mut probe = self.checked_pointer_probe(field, &[struct_name]);
        probe.validation = Validation::MatchingTargets;
        (!probe.struct_indices.is_empty()).then_some(probe)
    }

    /// Matches any listed exact type and checks the storage of every reached pointer target.
    ///
    /// Even an empty type selection checks the array and its targets for unreadable slots.
    #[must_use]
    pub fn checked_pointer_probe(
        &'f self,
        field: &'f str,
        struct_names: &[&str],
    ) -> PointerProbe<'f> {
        let struct_indices = self
            .structs()
            .filter_map(|structure| match structure.name() {
                Ok(name) if !struct_names.contains(&name) => None,
                _ => Some(structure.index()),
            })
            .collect();
        PointerProbe {
            field,
            struct_indices,
            validation: Validation::AllTargets,
        }
    }
}

impl<'f> TreeBuilder<'f> {
    /// Tests whether the selected array points to an existing instance of an exact target type.
    ///
    /// Null pointers and derived types do not match.
    ///
    /// # Errors
    ///
    /// Reports invalid layouts and out-of-range arrays. Strict and checked probes also reject
    /// missing owners, unclassifiable targets and missing matching instances. Checked probes
    /// additionally reject missing instances of other types.
    pub fn holds(
        &mut self,
        probe: &PointerProbe<'f>,
        record: &Record<'f>,
    ) -> Result<bool, DataForgeError> {
        let forge = record.forge;
        let def = record.def;
        let layout = self.layouts.get(forge, def.struct_index)?;
        let mut cursor = layout.cursor()?;
        let mut found = None;
        while let Some(slot) = cursor.next_slot()? {
            if slot.name == probe.field && slot.array && slot.data_type == DataType::StrongPointer {
                found = Some(slot);
                break;
            }
        }
        let Some(slot) = found else {
            return Ok(false);
        };
        let record_index = record.index as usize;
        let instance = u32::from(def.instance_index);
        let bytes = forge
            .instance(def.struct_index, instance)
            .ok_or_else(|| out_of_range("Record", record_index, "instance", instance.into()))
            .and_then(|owner| {
                owner.get(slot.start..slot.end).ok_or_else(|| {
                    out_of_range(
                        "Record",
                        record_index,
                        "instance byte",
                        slot.start.max(owner.len()) as u64,
                    )
                })
            });
        match bytes {
            Ok(bytes) => array_holds(forge, probe, record_index, words(bytes)),
            Err(error) if probe.validation != Validation::Populated => Err(error),
            Err(_) => Ok(false),
        }
    }
}

/// Returns whether the elements `first..first + count` of the pool of strong pointers hold a
/// pointer to an existing instance of a struct of `probe`.
fn array_holds(
    forge: &DataForge<'_>,
    probe: &PointerProbe<'_>,
    record: usize,
    [count, first]: [u32; 2],
) -> Result<bool, DataForgeError> {
    let pool = forge.value_count(ValueKind::StrongPointer);
    let end = u64::from(first) + u64::from(count);
    if end > pool as u64 {
        return Err(out_of_range("Record", record, "strong pointer pool", end));
    }
    let mut pointers = (first..first.saturating_add(count)).filter_map(|element| {
        pointer(element_bytes(forge, ValueKind::StrongPointer, element))
            .map(|target| (element, target))
    });
    if probe.validation != Validation::Populated {
        return strict_array_holds(forge, probe, pointers);
    }
    Ok(pointers.any(|(_, (struct_index, instance))| {
        probe.struct_indices.contains(&struct_index)
            && forge.instance(struct_index, instance).is_some()
    }))
}

fn strict_array_holds(
    forge: &DataForge<'_>,
    probe: &PointerProbe<'_>,
    pointers: impl Iterator<Item = (u32, (u32, u32))>,
) -> Result<bool, DataForgeError> {
    let mut matched = false;
    for (slot, (struct_index, instance)) in pointers {
        let Some(structure) = forge.struct_at(struct_index) else {
            return Err(out_of_range(
                "strong pointer pool",
                slot as usize,
                "struct",
                struct_index.into(),
            ));
        };
        let selected = probe.struct_indices.contains(&struct_index);
        if !selected && probe.validation == Validation::MatchingTargets {
            continue;
        }
        structure.name()?;
        if forge.instance(struct_index, instance).is_none() {
            return Err(out_of_range(
                "strong pointer pool",
                slot as usize,
                "struct instance",
                instance.into(),
            ));
        }
        matched |= selected;
    }
    Ok(matched)
}
