// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::{SocCaptureError, SocMemberError};
use p4kx_extraction::{Archive, CancelToken, EvidenceStatus};
use p4kx_testkit::{ArchiveBuilder, TestEntry};

use super::TestResult;
use crate::CatalogError;
use crate::catalog_queries::{ArchiveValuesOnly, AssetReadError, asset_query, terrain};
use crate::starmap_read::MAX_XML_LEN;

const PATH: &str = "surface.mtl";
const MATERIAL: &str = r#"<Material Name="fixture" SurfaceType="stone"/>"#;

fn failures(archive: &Archive, cancel: Option<&CancelToken>) -> [AssetReadError; 2] {
    [
        terrain::read_material_surfaces(archive, 0, cancel)
            .expect_err("checked material read must reject the input"),
        ArchiveValuesOnly::new(archive)
            .read_material_surfaces(0, cancel)
            .expect_err("unassessed material read must reject the input"),
    ]
}

#[test]
fn detached_members_are_rejected_before_projection() -> TestResult {
    let (_folder, archive) =
        super::archive(&ArchiveBuilder::new().entry(TestEntry::stored(PATH, MATERIAL)))?;
    let detached = archive.entries().first().ok_or("missing Entry")?.clone();
    let mut projected = false;
    let read = asset_query::verified_payload_with(&archive, &detached, None, |_| {
        projected = true;
        EvidenceStatus::Unassessed
    });
    assert!(
        matches!(
            read,
            Err(AssetReadError::Catalog(
                CatalogError::LocationPhysicsTarget(SocCaptureError::Origin)
            ))
        ),
        "a matching directory index cannot establish membership"
    );
    assert!(
        !projected,
        "a detached Entry must never reach the projection"
    );
    Ok(())
}

#[test]
fn material_reads_verify_checksums_and_reject_trailing_bytes() -> TestResult {
    let longer = TestEntry::deflated(PATH, format!("{MATERIAL}trailing"));
    for entry in [
        TestEntry::stored(PATH, MATERIAL).with_crc32c(0),
        TestEntry::deflated(PATH, MATERIAL).with_payload(longer.payload()),
    ] {
        let (_folder, archive) = super::archive(&ArchiveBuilder::new().entry(entry))?;
        for error in failures(&archive, None) {
            assert!(
                matches!(
                    error,
                    AssetReadError::Read { path, source: SocMemberError::Read(_) } if path == PATH
                ),
                "the verified read must fail even with a valid XML prefix"
            );
        }
    }
    Ok(())
}

#[test]
fn material_reads_keep_key_and_cancellation_errors() -> TestResult {
    let entry = TestEntry::stored(PATH, MATERIAL).encrypted();
    let (_folder, archive) = super::archive(&ArchiveBuilder::new().entry(entry))?;
    archive.set_key(p4kx_testkit::other_test_key());
    let cancel = CancelToken::new();
    cancel.cancel();
    for error in failures(&archive, Some(&cancel)) {
        assert!(
            matches!(error, AssetReadError::Catalog(CatalogError::Cancelled)),
            "cancellation precedes opening the encrypted member"
        );
    }
    for error in failures(&archive, None) {
        assert!(
            matches!(
                error,
                AssetReadError::Read { path, source: SocMemberError::Open(source) }
                    if path == PATH && source.is_wrong_key()
            ),
            "preserve the path and key failure"
        );
    }
    Ok(())
}

#[test]
fn material_reads_check_archive_freshness_before_the_xml_limit() -> TestResult {
    let entry = TestEntry::deflated(PATH, MATERIAL).with_uncompressed_size(MAX_XML_LEN + 1);
    let (folder, archive) = super::archive(&ArchiveBuilder::new().entry(entry))?;
    for error in failures(&archive, None) {
        assert!(
            matches!(error, AssetReadError::Limit(path) if path == PATH),
            "the declared length exceeds the XML limit"
        );
    }
    p4kx_testkit::write_build_manifest(folder.path(), "test-main", "5.0.0", "12345", "fixture")?;
    for error in failures(&archive, None) {
        assert!(
            matches!(
                error,
                AssetReadError::Catalog(CatalogError::ArchiveChanged(_))
            ),
            "a changed Build invalidates the Archive before selection"
        );
    }
    Ok(())
}
