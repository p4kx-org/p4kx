// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::HashMap;

use p4kx_dataforge::{DataForgeHeaderField, RecordJsonBytes};
use p4kx_extraction::{
    FieldOrigin, FieldOrigins, RecordJsonRecordField, RecordJsonSource, SourceCoordinateOmission,
    SourceLocation, SourceScope, SourceUseRole, SourceUses,
};

use super::Header;
use crate::record_change::RecordReadSite;
use crate::record_compare::RecordSurvey;
use crate::report_origins::{ReportOriginsError, put};
use crate::report_record_body::BodyOrigins;
use crate::{RecordChange, RecordChangeKind, RecordError, RecordSide};

const COUNTS: [(RecordChangeKind, &str); 5] = [
    (RecordChangeKind::Added, "added"),
    (RecordChangeKind::Removed, "removed"),
    (RecordChangeKind::Moved, "moved"),
    (RecordChangeKind::Changed, "changed"),
    (RecordChangeKind::Unreadable, "unreadable"),
];

pub(super) struct Decisions<'a> {
    uses: &'a SourceUses,
    scan: [FieldOrigin; 2],
    survey: Option<RecordSurvey>,
    members: HashMap<RecordChangeKind, Vec<FieldOrigin>>,
}

impl<'a> Decisions<'a> {
    pub(super) fn new(
        uses: &'a SourceUses,
        scopes: [Option<&SourceScope>; 2],
        survey: Option<RecordSurvey>,
    ) -> Result<Self, ReportOriginsError> {
        let counts = survey.map(|survey| survey.counts);
        let [old, new] = scopes;
        let scan = [
            scan(uses, old.zip(counts.map(|[old, _]| old)))?,
            scan(uses, new.zip(counts.map(|[_, new]| new)))?,
        ];
        Ok(Self {
            uses,
            scan,
            survey,
            members: HashMap::new(),
        })
    }

    pub(super) fn write(
        &mut self,
        fields: &mut FieldOrigins,
        path: &str,
        headers: [Option<Header<'_>>; 2],
        row: &RecordChange<'_>,
        body: &BodyOrigins<'_>,
    ) -> Result<(), ReportOriginsError> {
        let kind = row.kind();
        let [old, new] = headers;
        let mut origins = Vec::new();
        let one_sided = matches!(kind, RecordChangeKind::Added | RecordChangeKind::Removed);
        for (side, header, state) in [
            (RecordSide::Old, old, row.old_record()),
            (RecordSide::New, new, row.new_record()),
        ] {
            let Some(header) = header else { continue };
            origins.push(self.header(header, RecordJsonRecordField::Guid)?);
            let reached_state = row.errors().iter().any(|error| {
                error.side() == side
                    && error.site != RecordReadSite::Header(RecordJsonRecordField::FileName)
            });
            if state.is_some() || reached_state {
                origins.push(self.header(header, RecordJsonRecordField::FileName)?);
            }
            if one_sided && let Some(state) = state {
                origins.push(self.header(header, RecordJsonRecordField::Name)?);
                origins.push(self.tag(header, side)?);
                origins.push(self.structure(header, state.structure)?);
            }
        }
        if old.is_none() || new.is_none() {
            origins.extend(self.scan.iter().cloned());
        }
        for (index, error) in row.errors().iter().enumerate() {
            let failed_header = match error.side() {
                RecordSide::Old => old,
                RecordSide::New => new,
            };
            let origin = self.error(failed_header, error)?;
            let address = format!("{path}/errors/{index}");
            put(fields, &format!("{address}/side"), origin.clone())?;
            put(fields, &format!("{address}/reason"), origin.clone())?;
            origins.push(origin);
        }
        if kind == RecordChangeKind::Changed {
            origins.push(self.changed(headers, row, body)?);
        }
        let origin = self.uses.origin_with_origins(&origins, one_sided)?;
        self.members.entry(kind).or_default().push(origin.clone());
        put(fields, &format!("{path}/change"), origin)
    }

    pub(super) fn write_counts(&self, fields: &mut FieldOrigins) -> Result<(), ReportOriginsError> {
        for (kind, name) in COUNTS {
            let origin = match self.members.get(&kind) {
                Some(origins) => self.uses.origin_with_origins(
                    origins,
                    self.all_unmatched_counted(kind, origins.len()),
                )?,
                None => self.zero(kind)?,
            };
            put(fields, &format!("/records/counts/{name}"), origin)?;
        }
        Ok(())
    }

    fn all_unmatched_counted(&self, kind: RecordChangeKind, observed: usize) -> bool {
        let Some(RecordSurvey {
            counts: [old, new],
            pairs,
            ..
        }) = self.survey
        else {
            return false;
        };
        match kind {
            RecordChangeKind::Added => new.checked_sub(pairs) == Some(observed),
            RecordChangeKind::Removed => old.checked_sub(pairs) == Some(observed),
            _ => false,
        }
    }

    fn zero(&self, kind: RecordChangeKind) -> Result<FieldOrigin, ReportOriginsError> {
        let Some(RecordSurvey {
            counts: [old, new],
            pairs,
            ..
        }) = self.survey
        else {
            return Ok(self.uses.origin(&[], false));
        };
        let single = match kind {
            RecordChangeKind::Removed | RecordChangeKind::Moved | RecordChangeKind::Changed
                if old == 0 =>
            {
                Some(&self.scan[0])
            }
            RecordChangeKind::Added | RecordChangeKind::Moved | RecordChangeKind::Changed
                if new == 0 =>
            {
                Some(&self.scan[1])
            }
            _ => None,
        };
        if let Some(origin) = single {
            return Ok(origin.clone());
        }
        let exhaustive = match kind {
            RecordChangeKind::Added => new == pairs,
            RecordChangeKind::Removed => old == pairs,
            RecordChangeKind::Moved | RecordChangeKind::Changed => pairs == 0,
            RecordChangeKind::Unreadable => old == 0 && new == 0,
        };
        if exhaustive {
            return Ok(self.uses.origin_with_origins(&self.scan, true)?);
        }
        Ok(self.uses.origin(&[], false))
    }

    fn header(
        &self,
        header: Header<'_>,
        field: RecordJsonRecordField,
    ) -> Result<FieldOrigin, ReportOriginsError> {
        let site = header.use_role(
            RecordJsonSource::Record {
                index: header.index,
                field,
            },
            Some(SourceUseRole::Selector),
        )?;
        Ok(self.uses.origin(site.as_slice(), site.is_some()))
    }

    fn changed(
        &self,
        headers: [Option<Header<'_>>; 2],
        change: &RecordChange<'_>,
        body: &BodyOrigins<'_>,
    ) -> Result<FieldOrigin, ReportOriginsError> {
        if let Some(field) = change.fields().first() {
            return body.decision(field);
        }
        let ([Some(old), Some(new)], Some(before), Some(after)) =
            (headers, change.old_record(), change.new_record())
        else {
            return Ok(self.uses.origin(&[], false));
        };
        if before.name() != after.name() {
            let field = RecordJsonRecordField::Name;
            let evidence = [self.header(old, field)?, self.header(new, field)?];
            return Ok(self.uses.origin_with_origins(&evidence, true)?);
        }
        if before.tag() != after.tag() {
            let evidence = [
                self.tag(old, RecordSide::Old)?,
                self.tag(new, RecordSide::New)?,
            ];
            return Ok(self.uses.origin_with_origins(&evidence, true)?);
        }
        let evidence = [
            self.structure(old, before.structure)?,
            self.structure(new, after.structure)?,
        ];
        Ok(self.uses.origin_with_origins(&evidence, true)?)
    }

    fn tag(&self, header: Header<'_>, side: RecordSide) -> Result<FieldOrigin, ReportOriginsError> {
        let version = self.survey.map(|survey| {
            let [old, new] = survey.versions;
            match side {
                RecordSide::Old => old,
                RecordSide::New => new,
            }
        });
        let Some(version @ (6 | 8)) = version else {
            return Ok(self.uses.origin(&[], false));
        };
        let bytes = DataForgeHeaderField::Version.byte_span();
        let layout = header.use_role(
            RecordJsonSource::Bytes {
                start: bytes.start,
                end: bytes.end,
                kind: RecordJsonBytes::Slot,
            },
            Some(SourceUseRole::Selector),
        )?;
        let layout = self.uses.origin(layout.as_slice(), layout.is_some());
        if version == 8 {
            let tag = self.header(header, RecordJsonRecordField::Tag)?;
            return Ok(self.uses.origin_with_origins([&layout, &tag], true)?);
        }
        Ok(layout)
    }

    fn structure(&self, header: Header<'_>, index: u32) -> Result<FieldOrigin, ReportOriginsError> {
        let selector = self.header(header, RecordJsonRecordField::Struct)?;
        let name = header.use_role(
            RecordJsonSource::StructName { index },
            Some(SourceUseRole::Selector),
        )?;
        let name = self.uses.origin(name.as_slice(), name.is_some());
        Ok(self.uses.origin_with_origins([&selector, &name], true)?)
    }

    fn error(
        &self,
        header: Option<Header<'_>>,
        error: &RecordError,
    ) -> Result<FieldOrigin, ReportOriginsError> {
        let Some(header) = header else {
            return Ok(self.uses.origin(&[], false));
        };
        let selector = match error.site {
            RecordReadSite::Header(field) => field,
            RecordReadSite::StructName(_) | RecordReadSite::Body => RecordJsonRecordField::Struct,
        };
        let attempted = match error.site {
            RecordReadSite::Header(field) => Some(RecordJsonSource::Record {
                index: header.index,
                field,
            }),
            RecordReadSite::StructName(index) => Some(RecordJsonSource::StructName { index }),
            RecordReadSite::Body => None,
        };
        if let Some(site) = attempted {
            header.use_role(site, Some(SourceUseRole::Attempted))?;
        } else if let Some(scope) = header.scope {
            scope.at_opaque(
                SourceUseRole::Attempted,
                SourceCoordinateOmission::Unavailable,
            )?;
        }
        let known = self.header(header, selector)?;
        Ok(self.uses.origin_with_origins([&known], false)?)
    }
}

fn scan(
    uses: &SourceUses,
    input: Option<(&SourceScope, usize)>,
) -> Result<FieldOrigin, ReportOriginsError> {
    let Some((scope, records)) = input else {
        return Ok(uses.origin(&[], false));
    };
    let mut sites = vec![scope.at(
        SourceLocation::Subresource {
            namespace: "dataforgeHeader".into(),
            field: "recordCount".into(),
            indices: Vec::new(),
        },
        SourceUseRole::Selector,
    )?];
    if records != 0 {
        sites.push(scope.at(
            SourceLocation::Subresource {
                namespace: "dataforgeRecordHeaderRange".into(),
                field: "guid".into(),
                indices: vec![0, records as u64],
            },
            SourceUseRole::Selector,
        )?);
    }
    Ok(uses.origin(&sites, true))
}
