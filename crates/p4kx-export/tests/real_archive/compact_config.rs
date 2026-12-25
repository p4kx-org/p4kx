// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;

use p4kx_extraction::{Archive, KeyCheck, Language};

use super::{Digest, Pass, ReadScope, Schedule, TestResult, Timeline, refresh};

#[derive(Clone, Copy, Debug)]
pub(super) enum Plan {
    Serial,
    Staged,
    Overlap,
}

impl Plan {
    fn configured() -> TestResult<Self> {
        match env::var("P4KX_COMPACT_PLAN")?.as_str() {
            "serial" => Ok(Self::Serial),
            "staged" => Ok(Self::Staged),
            "overlap" => Ok(Self::Overlap),
            _ => Err("expected serial, staged or overlap".into()),
        }
    }

    pub(super) fn run<T: Send>(
        self,
        timeline: &Timeline,
        setup: impl FnOnce() -> TestResult<T> + Send,
        contracts: impl FnOnce() -> TestResult<T> + Send,
        slots: impl FnOnce() -> TestResult<T>,
        extras: impl FnOnce() -> TestResult<T> + Send,
    ) -> TestResult<[T; 4]> {
        let pair = match self {
            Self::Serial => Schedule::Serial,
            Self::Staged | Self::Overlap => Schedule::Overlap,
        };
        let other = match self {
            Self::Serial | Self::Staged => Schedule::Serial,
            Self::Overlap => Schedule::Overlap,
        };
        let primary = || timeline.pair(pair, "contracts", slots, contracts);
        let remaining = || timeline.pair(other, "extras", primary, extras);
        let (((slots, contracts), extras), setup) =
            timeline.pair(other, "index", remaining, setup)?;
        Ok([setup, contracts, slots, extras])
    }
}

#[derive(Clone, Copy)]
pub(super) enum Access {
    Default,
    Configured,
}

impl Access {
    pub(super) fn configured() -> TestResult<Self> {
        match env::var("P4KX_COMPACT_ACCESS")?.as_str() {
            "configured" => Ok(Self::Configured),
            "default" => Ok(Self::Default),
            _ => Err("expected default or configured".into()),
        }
    }

    #[must_use]
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Configured => "configured",
        }
    }

    pub(super) fn open(self) -> TestResult<Archive> {
        let path = p4kx_testkit::real_archive_path()?;
        match self {
            Self::Configured => Ok(Archive::open_with_key(
                path,
                Some(p4kx_testkit::real_archive_key()?),
            )?),
            Self::Default => Ok(Archive::open(path)?),
        }
    }

    pub(super) fn binding(self, archive: &Archive) -> TestResult<Digest> {
        let build = archive.build().ok_or("missing Archive Build")?;
        let mut digest = Digest::default();
        digest.frame(&(
            refresh::CACHE_FORMAT_VERSION,
            build.branch(),
            build.version(),
            build.change_number(),
            build.build_id(),
            self.name(),
            Language::English.code(),
            archive
                .path()
                .canonicalize()?
                .as_os_str()
                .as_encoded_bytes(),
            archive.file_len(),
            archive.file_modified(),
        ))?;
        Ok(digest)
    }

    pub(super) fn seed_binding(self, archive: &Archive) -> TestResult<Digest> {
        if matches!(self, Self::Configured) && archive.check_key()? != KeyCheck::Verified {
            return Err("cannot verify the configured Archive key for seed access".into());
        }
        self.binding(archive)
    }
}

pub(super) struct Config {
    pub(super) plan: Plan,
    pub(super) pass: Pass,
    pub(super) reference: Option<String>,
    pub(super) generation: Option<String>,
    pub(super) rebuild: bool,
    pub(super) access: Access,
    pub(super) retain_seed: bool,
}

impl Config {
    pub(super) fn read() -> TestResult<Self> {
        let plan = Plan::configured()?;
        let pass = Pass::configured()?;
        let serial = matches!(plan, Plan::Serial);
        let reference = if pass.verifies() && (!serial || pass.early()) {
            Some(env::var("P4KX_COMPACT_REFERENCE")?)
        } else {
            None
        };
        let rebuild = match env::var("P4KX_COMPACT_MINING")?.as_str() {
            "hit" => false,
            "rebuild" => true,
            _ => return Err("expected hit or rebuild".into()),
        };
        let baseline = pass == Pass::Verify && serial && rebuild;
        let generation = if pass == Pass::Oracle || baseline {
            None
        } else {
            Some(env::var("P4KX_COMPACT_GENERATION")?)
        };
        let retain_seed =
            baseline && env::var_os("P4KX_COMPACT_SEED").is_some_and(|name| name == "create");
        Ok(Self {
            plan,
            pass,
            reference,
            generation,
            rebuild,
            access: Access::configured()?,
            retain_seed,
        })
    }

    pub(super) fn identity(&self, scope: &ReadScope<'_, '_>) -> TestResult<Digest> {
        let mut digest = Digest::default();
        digest.frame(&(
            scope.build.change_number(),
            scope.build.build_id(),
            self.access.name(),
            self.rebuild,
        ))?;
        Ok(digest)
    }
}
