// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;
use std::error::Error;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use p4kx_extraction::{
    ArchiveWriteProtection, CancelToken, OwnedDirectoryPermit, OwnedFileToken,
    OwnedOutputCleanupError, OwnedOutputError,
};
use tempfile::{Builder, TempPath};

use super::{TestResult, refresh};

const PREFIX: &str = "p4kx-compact-";
const RANDOM_CHARS: usize = 24;

pub(super) enum Retention {
    Discard,
    Seed,
}

#[derive(Debug, thiserror::Error)]
#[error("compact refresh failed ({primary}) and cleanup failed ({cleanup})")]
struct CleanupFailure {
    #[source]
    primary: Box<dyn Error + Send + Sync>,
    cleanup: OwnedOutputCleanupError,
}

struct UnwindCleanup<'store> {
    pending: Option<&'store Store>,
}

impl Drop for UnwindCleanup<'_> {
    fn drop(&mut self) {
        use std::io::{self, Write as _};

        if let Some(store) = self.pending
            && let Err(error) = store.cleanup()
        {
            let _diagnostic = writeln!(
                io::stderr().lock(),
                "compact cleanup failed while unwinding: {error}"
            );
        }
    }
}

pub(super) struct Staged {
    path: TempPath,
    owner: OwnedFileToken,
}

pub(super) struct Store {
    directory: OwnedDirectoryPermit,
    guard: ArchiveWriteProtection,
    cancel: CancelToken,
}

impl Store {
    pub(super) fn scratch(source: &Path, cancel: &CancelToken) -> TestResult<Self> {
        let path = env::var_os("P4KX_CONSUMER_REFRESH_SCRATCH")
            .map(PathBuf::from)
            .ok_or("configure the isolated consumer scratch directory")?;
        Self::try_new(&path, source, cancel)
    }

    pub(super) fn try_new(path: &Path, source: &Path, cancel: &CancelToken) -> TestResult<Self> {
        if !path.is_absolute() {
            return Err("the consumer scratch directory must be absolute".into());
        }
        let guard = ArchiveWriteProtection::new(source, cancel.flag())?;
        Self::bind(path, guard, cancel.clone())
    }

    fn bind(path: &Path, guard: ArchiveWriteProtection, cancel: CancelToken) -> TestResult<Self> {
        guard.ensure_writable(path, cancel.flag())?;
        let directory =
            p4kx_extraction::validated_output_directory(path, Some(&guard), cancel.flag(), |_| {
                Ok(())
            })?;
        Ok(Self {
            directory,
            guard,
            cancel,
        })
    }

    #[must_use]
    pub(super) fn path(&self) -> &Path {
        self.directory.path()
    }

    pub(super) fn candidate(&self) -> TestResult<Self> {
        self.check(self.path())?;
        let mut builder = Builder::new();
        builder.prefix(PREFIX).rand_bytes(RANDOM_CHARS);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        // Only a bound permit can authenticate the directory for removal.
        let path = builder.tempdir_in(self.path())?.keep();
        self.child(&path)
    }

    fn cleanup(&self) -> Result<(), OwnedOutputCleanupError> {
        self.directory.cleanup(self.cancel.flag())
    }

    pub(super) fn with_candidate(
        &self,
        run: impl FnOnce(&Self) -> TestResult<Retention>,
    ) -> TestResult {
        let store = self.candidate()?;
        let mut cleanup = UnwindCleanup {
            pending: Some(&store),
        };
        let result = run(&store);
        cleanup.pending = None;
        if matches!(result, Ok(Retention::Seed)) {
            return Ok(());
        }
        match (result, store.cleanup()) {
            (Ok(_), Ok(())) => Ok(()),
            (Err(primary), Ok(())) => Err(primary),
            (Ok(_), Err(cleanup)) => Err(cleanup.into()),
            (Err(primary), Err(cleanup)) => Err(CleanupFailure { primary, cleanup }.into()),
        }
    }

    pub(super) fn seed(&self, name: &str) -> TestResult<Self> {
        if !name.strip_prefix(PREFIX).is_some_and(|suffix| {
            suffix.len() == RANDOM_CHARS && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
        }) {
            return Err("expected the private compact seed name".into());
        }
        self.child(&self.path().join(name))
    }

    fn child(&self, path: &Path) -> TestResult<Self> {
        self.check(path)?;
        Self::bind(path, self.guard.clone(), self.cancel.clone())
    }

    fn check(&self, path: &Path) -> TestResult {
        refresh::checkpoint(Some(&self.cancel))?;
        self.directory
            .ensure_namespace_writable(path, self.cancel.flag())?;
        self.guard.ensure_writable(path, self.cancel.flag())?;
        Ok(())
    }

    fn target(&self, name: &str) -> TestResult<PathBuf> {
        let path = self.path().join(name);
        if path.parent() != Some(self.path()) {
            return Err("invalid compact file name".into());
        }
        self.check(&path)?;
        Ok(path)
    }

    pub(super) fn create(&self, name: &str) -> TestResult<(File, OwnedFileToken)> {
        let path = self.target(name)?;
        Ok(
            p4kx_extraction::create_output_file(&path, Some(&self.guard), self.cancel.flag())?
                .into_parts(),
        )
    }

    pub(super) fn verify_writer(&self, name: &str, owner: &OwnedFileToken) -> TestResult {
        owner.ensure_writable(&self.target(name)?, self.cancel.flag())?;
        Ok(())
    }

    pub(super) fn open(&self, name: &str, limit: u64) -> TestResult<File> {
        let path = self.target(name)?;
        let metadata = fs::symlink_metadata(&path)?;
        if !metadata.is_file()
            || p4kx_extraction::is_redirected_metadata(&metadata)
            || metadata.len() > limit
        {
            return Err("expected a bounded regular compact file".into());
        }
        Ok(File::open(path)?)
    }

    pub(super) fn stage(&self, bytes: &[u8]) -> TestResult<Staged> {
        use std::io::Write as _;

        self.check(self.path())?;
        let temporary = Builder::new()
            .disable_cleanup(true)
            .make_in(self.path(), |path| {
                p4kx_extraction::create_output_file(path, Some(&self.guard), self.cancel.flag())
                    .map_err(OwnedOutputError::into_io_error)
            })?;
        let (created, path) = temporary.into_parts();
        let (mut file, owner) = created.into_parts();
        self.check(&path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(Staged { path, owner })
    }

    pub(super) fn publish(
        &self,
        staged: Staged,
        name: &str,
        check: impl FnOnce() -> TestResult,
    ) -> TestResult {
        let target = self.target(name)?;
        check()?;
        self.check(&staged.path)?;
        staged
            .owner
            .ensure_writable(&staged.path, self.cancel.flag())?;
        staged
            .path
            .persist_noclobber(target)
            .map_err(|error| error.error)?;
        Ok(())
    }
}
