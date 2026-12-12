// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::entry_path;
use crate::file_receipt::{self, StagedReceiptPublication, finish_staged_receipt};
use crate::origin_companion::write_selected_origin_companion;
use crate::output_file::StagedOutput;
use crate::source::SourceEntry;
use crate::write::{Destination, EntryWriter, write_error};
use crate::{
    ConflictPolicy, ExtractionError, FieldOrigin, FileReceipt, OriginArtifactDigest,
    OriginDigestWriter, OriginOutputAddress, SourceInventory,
};

pub(super) enum ImageWrite {
    Written {
        path: String,
        digest: OriginArtifactDigest,
        origin_receipt: Option<String>,
        failure: Option<ExtractionError>,
    },
    Kept,
    Cancelled,
}

struct ImagePaths<'path> {
    relative: &'path Path,
    companion: PathBuf,
    companion_file: PathBuf,
    path: String,
    receipt_path: String,
}

impl<'path> ImagePaths<'path> {
    fn prepare(
        writer: &EntryWriter<'_>,
        entry: &SourceEntry<'_>,
        output: &'path Path,
    ) -> Result<Self, ExtractionError> {
        let relative = output
            .strip_prefix(writer.target)
            .map_err(|_| ExtractionError::UnsafePath)?;
        let path = entry_path::report_path(relative)?;
        let companion = file_receipt::companion_path(relative)
            .map_err(|error| write_error(output.to_path_buf(), error))?;
        let companion_file = writer.target.join(&companion);
        if !writer.tracker.artifacts.same_image_path(output, &path) {
            for relative_path in [relative, companion.as_path()] {
                writer
                    .case_collision(relative_path, entry)
                    .map_err(|error| {
                        write_error(writer.target.join(relative_path), io::Error::other(error))
                    })?;
            }
        }
        crate::portable_name::check_path_length(&companion_file)
            .map_err(|error| write_error(companion_file.clone(), io::Error::other(error)))?;
        let receipt_path = entry_path::report_path(&companion)?;
        Ok(Self {
            relative,
            companion,
            companion_file,
            path,
            receipt_path,
        })
    }
}

impl EntryWriter<'_> {
    pub(super) fn publish_image(
        &self,
        entry: &SourceEntry<'_>,
        destination: &Destination,
        bytes: &[u8],
        (origin, inventory): (&FieldOrigin, &SourceInventory),
    ) -> Result<ImageWrite, ExtractionError> {
        let paths = ImagePaths::prepare(self, entry, &destination.file)?;
        let receipt = FileReceipt::for_staged_replacement(
            &destination.file,
            self.protection,
            self.cancel.cloned().unwrap_or_default(),
        )
        .map_err(|error| write_error(paths.companion_file.clone(), error))?;
        let selected = inventory.select_uses(origin.source_uses_refs())?;
        let (temporary, mut file, ownership) = self.temporary(&destination.folder)?;
        let cleanup =
            |result| crate::output_cleanup::extraction(result, &ownership, &temporary, self.cancel);
        let mut sink = OriginDigestWriter::new(&mut file);
        let measured = sink.write_all(bytes).and_then(|()| sink.finish());
        drop(file);
        let digest = match measured {
            Ok(digest) => digest,
            Err(error) => return cleanup(Err(write_error(destination.file.clone(), error))),
        };
        let staged = StagedOutput::new(
            &temporary,
            &destination.file,
            &ownership,
            self.protection,
            self.cancel,
        );
        let result = receipt.publish_staged_with_policy(
            &staged,
            digest.clone(),
            self.policy,
            || self.receipt_checkpoint(),
            || self.tracker.artifacts.invalidate(&destination.file),
            |writer, binding| {
                write_selected_origin_companion(
                    writer,
                    binding,
                    &selected,
                    [(&OriginOutputAddress::OpaquePayload, origin)],
                )
            },
        );
        match result {
            None => cleanup(Ok(ImageWrite::Kept)),
            Some(StagedReceiptPublication::Uncommitted(error)) => {
                if error.kind() == io::ErrorKind::Interrupted && self.tracker.should_stop() {
                    return cleanup(Ok(ImageWrite::Cancelled));
                }
                cleanup(Err(write_error(destination.file.clone(), error)))
            }
            Some(StagedReceiptPublication::Committed {
                receipt,
                retirement,
            }) => {
                Ok(self.finish_image(entry.index(), paths, digest, (receipt, retirement), &staged))
            }
        }
    }

    fn finish_image(
        &self,
        source_index: usize,
        paths: ImagePaths<'_>,
        digest: OriginArtifactDigest,
        (receipt, retirement): (Option<io::Result<()>>, io::Result<()>),
        staged: &StagedOutput<'_>,
    ) -> ImageWrite {
        self.tracker.written.record(paths.relative, source_index);
        self.tracker
            .artifacts
            .insert_image(staged.output(), paths.path.clone(), source_index);
        let origin_receipt = receipt.as_ref().is_some_and(Result::is_ok).then(|| {
            self.tracker.written.record(&paths.companion, source_index);
            paths.receipt_path
        });
        let result = finish_staged_receipt(receipt, retirement)
            .map_err(|error| write_error(paths.companion_file, error));
        let failure = if self.policy == ConflictPolicy::Skip {
            crate::output_cleanup::extraction(
                result,
                staged.owner(),
                staged.temporary(),
                self.cancel,
            )
            .err()
        } else {
            result.err()
        };
        ImageWrite::Written {
            path: paths.path,
            digest,
            origin_receipt,
            failure,
        }
    }
}
