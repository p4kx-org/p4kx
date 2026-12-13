// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Compare SOC attachment getters with independently rendered entity XML.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::io;

use p4kx_chunks::{ChunkFile, ChunkType, Container};
use p4kx_extraction::{Archive, ArchiveWatch, Entry, PathIndex};
use p4kx_model::{SocEntity, SocEntityFile, SocSourceValue};
use roxmltree::{Document, Node};

use super::real_soc_rooms::{self, TestResult};

const ENTITIES: ChunkType = ChunkType::new(Container::CrCh, 0x0004);

#[test]
#[ignore = "installed Archive: set P4KX_DATA_P4K and P4KX_SOC_CONTAINERS"]
#[expect(
    clippy::print_stdout,
    reason = "report only the Build and aggregate coverage"
)]
fn installed_soc_attachments_match_entity_xml() -> TestResult {
    let paths = env::var("P4KX_SOC_CONTAINERS")?;
    let archive = Archive::open_with_key(
        p4kx_testkit::real_archive_path()?,
        Some(p4kx_testkit::real_archive_key()?),
    )
    .map_err(|_| "open configured Archive")?;
    let build: u64 = archive
        .build()
        .ok_or("missing Build")?
        .change_number()
        .parse()?;
    let watch = ArchiveWatch::new(&archive);
    let index = PathIndex::new(&archive);
    let mut selected = BTreeSet::new();
    let mut coverage = Coverage::default();
    for (index_in_list, path) in paths.lines().enumerate() {
        let line = index_in_list + 1;
        if !has_extension(path, "socpak") {
            return Err(format!("line {line}: expected a socpak Entry path").into());
        }
        let mut matches = index.matching_entries_with(path, |_| {
            watch
                .poll()
                .map_err(|_| io::Error::other("Archive changed during lookup"))
        })?;
        let entry = matches
            .next()
            .transpose()?
            .ok_or_else(|| format!("line {line}: missing container in Build {build}"))?;
        if matches.next().transpose()?.is_some() || !selected.insert(entry.index()) {
            return Err(format!("line {line}: ambiguous or repeated container").into());
        }
        coverage
            .compare_container(&archive, entry)
            .map_err(|error| format!("line {line}: {error}"))?;
    }
    coverage.require_present()?;
    watch
        .check()
        .map_err(|_| "Archive changed during verification")?;
    println!(
        "SOC attachments build={build} containers={} entities={} observations={} present={:?}",
        selected.len(),
        coverage.entities,
        coverage.entities * coverage.present.len(),
        coverage.present
    );
    Ok(())
}

fn has_extension(path: &str, expected: &str) -> bool {
    path.rsplit_once('.')
        .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case(expected))
}

#[derive(Default)]
struct Coverage {
    entities: usize,
    present: BTreeMap<&'static str, usize>,
}

impl Coverage {
    fn require_present(&self) -> TestResult {
        if self.entities == 0 {
            return Err("no SOC entities checked".into());
        }
        for (field, count) in &self.present {
            if *count == 0 {
                return Err(format!("no present observation for {field}").into());
            }
        }
        Ok(())
    }

    fn compare_container(&mut self, archive: &Archive, entry: &Entry) -> TestResult {
        let mut reader = archive
            .open_entry_verified(entry)
            .map_err(|_| "open container for verification")?
            .reject_overlong();
        io::copy(&mut reader, &mut io::sink()).map_err(|_| "verify complete container")?;
        let container = archive
            .open_container(entry)
            .map_err(|_| "open selected container")?;
        let before = self.entities;
        for stream in container
            .entries()
            .iter()
            .filter(|entry| has_extension(entry.path(), "soc"))
        {
            let bytes = real_soc_rooms::bytes(&container, stream)?;
            self.compare_stream(&bytes)
                .map_err(|error| format!("member {}: {error}", stream.index()))?;
        }
        if self.entities == before {
            return Err("selected container has no direct SOC entities".into());
        }
        Ok(())
    }

    fn compare_stream(&mut self, bytes: &[u8]) -> TestResult {
        let raw = ChunkFile::parse(bytes)?;
        let file = SocEntityFile::parse(bytes)?;
        let mut chunks = file.entity_chunks();
        for (index, _) in raw.chunks_of(ENTITIES) {
            let chunk = chunks
                .next()
                .ok_or("missing entity chunk")?
                .map_err(|_| "decode SDK entity chunk")?;
            if chunk.chunk_index() != index || chunk.document().is_lossy() {
                return Err("out-of-order or lossy entity chunk".into());
            }
            let payload = raw.chunk_data(index).ok_or("missing entity payload")?;
            let mut xml = Vec::new();
            p4kx_cryxml::read(payload)
                .map_err(|_| "decode comparison XML")?
                .write_to(&mut xml)
                .map_err(|_| "render comparison XML")?;
            let document =
                Document::parse(str::from_utf8(&xml)?).map_err(|_| "parse rendered entity XML")?;
            let children = document.root_element().children().filter(Node::is_element);
            let mut entities = chunk.entities();
            for (ordinal, node) in children.enumerate() {
                if !node.tag_name().name().eq_ignore_ascii_case("Entity") {
                    continue;
                }
                let entity = entities.next().ok_or("missing direct entity")?;
                if entity.ordinal() != ordinal {
                    return Err("wrong physical entity slot".into());
                }
                self.compare_entity(node, entity)
                    .map_err(|error| format!("chunk {index}, entity {ordinal}: {error}"))?;
            }
            if entities.next().is_some() {
                return Err("extra SDK entity".into());
            }
        }
        if chunks.next().is_some() {
            return Err("extra SDK entity chunk".into());
        }
        Ok(())
    }

    fn compare_entity(&mut self, node: Node<'_, '_>, entity: SocEntity<'_>) -> TestResult {
        self.check(node, "Radius", entity.radius(), finite)?;
        self.check(node, "AttachmentType", entity.attachment_type(), label)?;
        self.check(node, "AttachmentTarget", entity.attachment_target(), label)?;
        self.check(
            node,
            "ParentOffsetPos",
            entity.parent_offset_position(),
            vector,
        )?;
        self.check(
            node,
            "ParentOffsetRot",
            entity.parent_offset_rotation(),
            vector,
        )?;
        self.check(
            node,
            "ParentOffsetScale",
            entity.parent_offset_scale(),
            finite,
        )?;
        self.entities += 1;
        Ok(())
    }

    fn check<'xml, T: Copy + PartialEq>(
        &mut self,
        node: Node<'xml, '_>,
        field: &'static str,
        actual: SocSourceValue<T>,
        parse: impl FnOnce(&'xml str) -> Option<T>,
    ) -> TestResult {
        let count = self.present.entry(field).or_default();
        let expected = match node.attribute(field) {
            Some(text) => {
                let value =
                    parse(text).ok_or_else(|| format!("invalid comparison input for {field}"))?;
                *count += 1;
                SocSourceValue::Present(value)
            }
            None => SocSourceValue::Absent,
        };
        if actual != expected {
            return Err(format!("{field} differs from rendered XML").into());
        }
        Ok(())
    }
}

fn label(text: &str) -> Option<&str> {
    (!text.trim().is_empty()).then_some(text)
}

fn finite(text: &str) -> Option<f64> {
    let number: f64 = text.trim().parse().ok()?;
    number.is_finite().then_some(number)
}

fn vector<const N: usize>(text: &str) -> Option<[f64; N]> {
    let mut parts = text.split(',');
    let mut values = [0.0; N];
    for value in &mut values {
        *value = finite(parts.next()?)?;
    }
    parts.next().is_none().then_some(values)
}

#[test]
fn comparison_tracks_direct_slots_across_binary_and_text_chunks() -> TestResult {
    use p4kx_testkit::{CryXmlByteOrder, CryXmlSignature, TestChunkFile, TestElement};

    let xml = TestElement::new("Entities")
        .child(TestElement::new("Other").child(TestElement::new("Entity")))
        .child(
            TestElement::new("Entity")
                .attribute("Radius", "0")
                .attribute("AttachmentType", "Type")
                .attribute("AttachmentTarget", " A & B ")
                .attribute("ParentOffsetPos", "1,-2,3")
                .attribute("ParentOffsetRot", "2,3,4,5")
                .attribute("ParentOffsetScale", "0.75"),
        )
        .to_cryxml(CryXmlSignature::CryXmlB, CryXmlByteOrder::Little);
    let bytes = TestChunkFile::crch()
        .chunk(ENTITIES.id(), 3, xml)
        .chunk(
            ENTITIES.id(),
            3,
            b"<Entities><Entity/></Entities>".as_slice(),
        )
        .bytes();
    let mut coverage = Coverage::default();
    coverage.compare_stream(&bytes)?;
    coverage.require_present()?;
    assert_eq!(coverage.entities, 2, "only direct entities in both chunks");
    assert_eq!(coverage.present.len(), 6, "all six getters compared");
    assert!(
        coverage.present.values().all(|&count| count == 1),
        "one present and one absent per field"
    );
    Ok(())
}

#[test]
fn comparison_rejects_empty_and_partial_coverage() -> TestResult {
    use p4kx_testkit::TestChunkFile;

    let mut coverage = Coverage::default();
    assert!(coverage.require_present().is_err(), "empty selection");
    let bytes = TestChunkFile::crch()
        .chunk(
            ENTITIES.id(),
            3,
            br#"<Entities><Entity Radius="0"/></Entities>"#.as_slice(),
        )
        .bytes();
    coverage.compare_stream(&bytes)?;
    assert!(
        coverage.require_present().is_err(),
        "missing positive attachment observations"
    );
    let invalid = TestChunkFile::crch()
        .chunk(
            ENTITIES.id(),
            3,
            br#"<Entities><Entity Radius="NaN"/></Entities>"#.as_slice(),
        )
        .bytes();
    assert!(
        coverage.compare_stream(&invalid).is_err(),
        "unverified numeric input"
    );
    Ok(())
}

#[test]
fn comparison_rejects_different_values_and_missing_states() -> TestResult {
    let doc = Document::parse(r#"<Entity Radius="1"/>"#)?;
    let node = doc.root_element();
    let mut coverage = Coverage::default();
    for actual in [SocSourceValue::Absent, SocSourceValue::Present(0.0)] {
        let error = coverage
            .check(node, "Radius", actual, finite)
            .expect_err("present radius must match its original value");
        assert_eq!(error.to_string(), "Radius differs from rendered XML");
    }
    assert!(
        coverage
            .check(
                node,
                "ParentOffsetScale",
                SocSourceValue::Present(1.0),
                finite
            )
            .is_err(),
        "an absent scale cannot be replaced by a default"
    );
    Ok(())
}
