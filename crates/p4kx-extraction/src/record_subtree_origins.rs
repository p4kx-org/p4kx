// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io;

use p4kx_dataforge::{RecordJsonObserver, RecordJsonSource, RecordJsonUse};

use crate::{
    DataForgeOrigin, FieldOrigins, FieldPath, RecordJsonLocation, SourceInput, SourceLocation,
    SourceScope, SourceUseRole, SourceUses,
};

pub(super) fn bound_source(origin: &DataForgeOrigin) -> (SourceInput<'_>, bool) {
    match origin {
        DataForgeOrigin::Archive(entry) => (
            SourceInput::Archive(entry),
            entry.ancestors().all(|step| step.is_some()),
        ),
        DataForgeOrigin::File(file) => (SourceInput::File(file), true),
        _ => (SourceInput::Unknown, false),
    }
}

pub(super) fn header_location(index: u32, field: &str) -> SourceLocation {
    SourceLocation::Subresource {
        namespace: "dataforgeRecordHeader".into(),
        indices: vec![u64::from(index)],
        field: field.into(),
    }
}

pub(super) struct Capture<'a> {
    uses: &'a SourceUses,
    scope: &'a SourceScope,
    complete: bool,
    identity: [crate::SourceUse; 3],
    prefix: String,
    pub(super) fields: FieldOrigins,
}

impl<'a> Capture<'a> {
    pub(super) fn new(
        uses: &'a SourceUses,
        scope: &'a SourceScope,
        complete: bool,
        index: u32,
        owner_type: u32,
    ) -> Result<Self, crate::SourceEvidenceError> {
        let selector =
            |field: &str| scope.at(header_location(index, field), SourceUseRole::Selector);
        Ok(Self {
            uses,
            scope,
            complete,
            identity: [
                selector("guid")?,
                selector("sourceType")?,
                scope.at(
                    SourceLocation::Subresource {
                        namespace: "dataforgeStructDefinition".to_owned(),
                        indices: vec![u64::from(owner_type)],
                        field: "name".to_owned(),
                    },
                    SourceUseRole::Selector,
                )?,
            ],
            prefix: String::new(),
            fields: FieldOrigins::new(),
        })
    }

    pub(super) fn select(&mut self, path: &FieldPath) {
        self.prefix.clear();
        self.prefix.push_str(path.as_str());
    }

    fn record(
        &mut self,
        pointer: &str,
        locations: impl IntoIterator<Item = Option<RecordJsonLocation>>,
        mut complete: bool,
    ) -> io::Result<()> {
        let mut uses = self.identity.to_vec();
        for location in locations {
            if let Some(located) = location {
                uses.push(
                    self.scope
                        .at(located.location, located.role)
                        .map_err(io::Error::other)?,
                );
            } else {
                complete = false;
            }
        }
        let origin = self.uses.origin(&uses, complete && self.complete);
        let path = if self.prefix.is_empty() {
            FieldPath::parse(pointer)
        } else {
            FieldPath::parse(&format!("{}{pointer}", self.prefix))
        }
        .map_err(io::Error::other)?;
        self.fields.insert(path, origin).map_err(io::Error::other)
    }
}

impl RecordJsonObserver for Capture<'_> {
    fn value(
        &mut self,
        pointer: &str,
        sources: &[RecordJsonSource<'_>],
        complete: bool,
    ) -> io::Result<()> {
        self.record(
            pointer,
            sources.iter().copied().map(RecordJsonLocation::of),
            complete,
        )
    }

    fn reference_value(
        &mut self,
        pointer: &str,
        sources: &[RecordJsonUse],
        complete: bool,
    ) -> io::Result<()> {
        self.record(
            pointer,
            sources.iter().map(RecordJsonLocation::of_use),
            complete,
        )
    }
}
