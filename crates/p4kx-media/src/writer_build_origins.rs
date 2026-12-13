// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::{
    Archive, BuildManifestObservation, BuildManifestOutcome, FieldPath, InputScope, SourceInput,
    SourceUseRole,
};

use crate::build_projection;
use crate::origin_build::RootBuildOrigin;
use crate::origin_capture::OriginSite;
use crate::origin_contract::{OriginProfile, OriginStream};
use crate::origin_input::MediaOriginInput;
use crate::origin_resolver::OriginResolver;
use crate::origin_subject::OriginSubject;
use crate::{
    MediaError, MediaIssue, MediaWriter, RootSource, Status, Subresource, origin_build_map,
    origin_error,
};

impl MediaWriter<'_> {
    pub(crate) fn bind_build(
        &self,
        archive: &Archive,
        root: &mut RootSource,
    ) -> Result<(), MediaError> {
        let authority = self.origins.observer()?;
        if !authority.root.is_same_input(archive.input_origin()) {
            return Err(origin_error::foreign());
        }
        let manifest = archive.build_manifest_observation();
        let input = self.build_input(manifest)?;
        root.build_origin = Some(RootBuildOrigin {
            owner: self.origins.owner.clone(),
            root: authority.root,
            input,
            outcome: manifest.outcome(),
            fingerprint: build_projection::fingerprint(
                root.build.as_ref(),
                self.limits.record_bytes,
                self.checkpoint,
            )?,
        });
        Ok(())
    }

    fn build_input(
        &self,
        observed: &BuildManifestObservation,
    ) -> Result<Option<MediaOriginInput>, MediaError> {
        if let Some(origin) = observed.origin() {
            let scope = self
                .origins
                .owner
                .observe(SourceInput::BuildManifest(origin), InputScope::Payload)
                .map_err(origin_error::evidence)?;
            return Ok(Some(MediaOriginInput {
                owner: self.origins.owner.clone(),
                scope,
                details_limited: false,
                archive_file_length: None,
            }));
        }
        self.build_attempt(observed.outcome())?;
        Ok(None)
    }

    fn build_attempt(&self, outcome: BuildManifestOutcome) -> Result<(), MediaError> {
        let scope = self
            .origins
            .owner
            .observe(SourceInput::Unknown, InputScope::Payload)
            .map_err(origin_error::evidence)?;
        let attempted = MediaOriginInput {
            owner: self.origins.owner.clone(),
            scope,
            details_limited: false,
            archive_file_length: None,
        };
        let field = match outcome {
            BuildManifestOutcome::Missing => "missing",
            BuildManifestOutcome::Unreadable => "unreadable",
            BuildManifestOutcome::Parsed | BuildManifestOutcome::Malformed | _ => "unavailable",
        };
        self.capture_origins().add(
            &attempted,
            InputScope::Payload,
            OriginSite::new("build-manifest", &[], field),
            SourceUseRole::Attempted,
            self,
        )?;
        Ok(())
    }

    pub(crate) fn archive_root_record(
        &mut self,
        subresource: &Subresource,
        status: Status,
        root: &RootSource,
        issues: &[MediaIssue],
    ) -> Result<(), MediaError> {
        let mut prepared =
            origin_build_map::prepare(root, "/data/build", OriginProfile::ArchiveBuild, self)?;
        if let Some(input) = &root.size_origin
            && input.owner.is_same_inventory(&self.origins.owner)
        {
            let path =
                FieldPath::parse("/data/size").map_err(|cause| origin_error::address(&cause))?;
            let origin = input.archive_file_size_origin(root.size, self.limits.record_bytes)?;
            prepared.insert(&path, origin, self)?;
        }
        crate::origin_build::installation_flags::insert(
            root,
            "/data/installation_flags",
            &mut prepared,
            self,
        )?;
        self.record_with_origins(subresource, status, root, issues, prepared)
    }

    pub(crate) fn index_projections(&mut self, root: &RootSource) -> Result<(), MediaError> {
        self.index_build(root)?;
        self.index_installation_flags(root)
    }

    fn index_build(&mut self, root: &RootSource) -> Result<(), MediaError> {
        let payload = build_projection::bytes(
            &root.build.as_ref(),
            self.limits.record_bytes,
            self.checkpoint,
        )?;
        let prepared =
            origin_build_map::prepare(root, "/source/build", OriginProfile::IndexBuild, self)?;
        self.emit_index_projection(OriginStream::IndexBuild, &payload, &prepared)
    }

    fn index_installation_flags(&mut self, root: &RootSource) -> Result<(), MediaError> {
        let stream = OriginStream::IndexInstallationFlags;
        let payload = build_projection::bytes(
            &root.installation_flags,
            self.limits.record_bytes,
            self.checkpoint,
        )?;
        let mut prepared = self.record_origins();
        prepared.set_profile(OriginProfile::IndexInstallationFlags);
        crate::origin_build::installation_flags::insert(
            root,
            stream.index_address().ok_or_else(origin_error::foreign)?,
            &mut prepared,
            self,
        )?;
        self.emit_index_projection(stream, &payload, &prepared)
    }

    fn emit_index_projection(
        &mut self,
        stream: OriginStream,
        payload: &[u8],
        prepared: &crate::origin_prepared::PreparedRecordOrigins,
    ) -> Result<(), MediaError> {
        let profile = stream.index_profile().ok_or_else(origin_error::foreign)?;
        let resolver = OriginResolver {
            owner: &self.origins.owner,
            root: None,
            source: None,
            source_prefix: "",
            subject: OriginSubject::IndexProjection,
            artifact: None,
            builtin: None,
            subresource: None,
            detail_bytes: self.limits.record_bytes,
        };
        self.origin_transport
            .emit(stream, profile, payload, &resolver, Some(prepared))?;
        prepared.require_consumed()
    }
}
