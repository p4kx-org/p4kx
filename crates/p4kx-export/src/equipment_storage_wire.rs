// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use serde::ser::{SerializeMap, SerializeStruct};
use serde::{Serialize, Serializer};

use super::fit::{StorageCheck, StorageFootprint, StorageSpace};
use super::storage_field::Marker;

struct Origins<const N: usize> {
    fields: [(&'static str, Marker); N],
    axes: Option<([&'static str; 3], Marker)>,
}

impl<const N: usize> Serialize for Origins<N> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map =
            serializer.serialize_map(Some(N + self.axes.map_or(0, |(paths, _)| paths.len())))?;
        for (path, marker) in self.fields {
            map.serialize_entry(path, &marker)?;
        }
        if let Some((paths, marker)) = self.axes {
            for path in paths {
                map.serialize_entry(path, &marker)?;
            }
        }
        map.end()
    }
}

impl Serialize for StorageFootprint {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut value = serializer.serialize_struct("StorageFootprint", 3)?;
        value.serialize_field("volumeMicroScu", &self.volume_micro_scu.value())?;
        value.serialize_field("dimensions", &self.dimensions.value())?;
        let axes = self.dimensions.value().map(|_| {
            (
                ["/dimensions/0", "/dimensions/1", "/dimensions/2"],
                self.dimensions.marker,
            )
        });
        let origins = Origins {
            fields: [
                ("/volumeMicroScu", self.volume_micro_scu.marker),
                ("/dimensions", self.dimensions.marker),
            ],
            axes,
        };
        value.serialize_field("fieldOrigins", &origins)?;
        value.end()
    }
}

impl Serialize for StorageSpace {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut value = serializer.serialize_struct("StorageSpace", 4)?;
        value.serialize_field("capacityMicroScu", &self.capacity_micro_scu.value())?;
        value.serialize_field("interior", &self.interior.value())?;
        value.serialize_field("noDeclaredExclusions", &self.no_declared_exclusions.value())?;
        let axes = self.interior.value().map(|_| {
            (
                ["/interior/0", "/interior/1", "/interior/2"],
                self.interior.marker,
            )
        });
        let origins = Origins {
            fields: [
                ("/capacityMicroScu", self.capacity_micro_scu.marker),
                ("/interior", self.interior.marker),
                ("/noDeclaredExclusions", self.no_declared_exclusions.marker),
            ],
            axes,
        };
        value.serialize_field("fieldOrigins", &origins)?;
        value.end()
    }
}

impl Serialize for StorageCheck {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut value = serializer.serialize_struct("StorageCheck", 4)?;
        value.serialize_field("volume", &self.volume.value())?;
        value.serialize_field("dimensions", &self.dimensions.value())?;
        value.serialize_field(
            "uncheckedRestrictions",
            &self.unchecked_restrictions.value(),
        )?;
        let origins = Origins {
            fields: [
                ("/volume", self.volume.marker),
                ("/dimensions", self.dimensions.marker),
                ("/uncheckedRestrictions", self.unchecked_restrictions.marker),
            ],
            axes: None,
        };
        value.serialize_field("fieldOrigins", &origins)?;
        value.end()
    }
}
