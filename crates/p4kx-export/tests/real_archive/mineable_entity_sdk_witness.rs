// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::ENTITY_TYPE;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordCoverage, CatalogRecordSelection,
    DatasetAvailability, MineableBaseSignature, MineableEntity,
};
use p4kx_extraction::{
    Archive, ArchiveWatch, DataForge, DataForgeEntry, DataForgeOrigin, InputScope, RecordTree,
    SourceEncryption, SourceInput, SourceScope, SourceUses, Value as Original,
};
use p4kx_testkit::{real_archive_key, real_archive_path};
use serde_json::Value;

use super::TestResult;
use crate::authored_component_witness::{compare_marker_row, read_scoped_full_catalog};
use crate::real_archive_catalog_table_parity::{Origins, require_marker_inventory};
use crate::real_archive_item_durability::{self as proof, Trace};
use crate::real_archive_verification::print_line;

#[path = "mineable_entity_sdk_original.rs"]
mod original;
#[path = "mineable_entity_sdk_sample.rs"]
mod sample;

use self::original::field;
use self::sample::{MINING, RADAR, SignatureLayout};

const MINEABLE_ROWS: &str = "/definitions/mineableEntities/rows";

#[test]
#[ignore = "real Archive: set P4KX_DATA_P4K and run this test with --ignored"]
fn installed_mineable_entity_sdk_preserves_original_links_and_both_scan_sources() -> TestResult {
    let archive = Archive::open_with_key(real_archive_path()?, real_archive_key().ok())
        .map_err(|_| "open the installed Archive")?;
    let build = archive
        .build()
        .ok_or("the installed Archive needs a Build")?;
    let identity = [
        build.branch(),
        build.version(),
        build.change_number(),
        build.build_id(),
    ];
    assert!(
        identity.iter().all(|part| !part.trim().is_empty()),
        "the installed Mineable witness uses the exact four-part Build identity"
    );
    let watch = ArchiveWatch::new(&archive);
    watch
        .check()
        .map_err(|_| "validate Archive before decoding")?;
    let entry = DataForgeEntry::read(&archive).map_err(|_| "decode the original DataForge")?;
    let forge = entry.open().map_err(|_| "open the original DataForge")?;
    let global = sample::layout(&forge, &watch)?;
    let owner = sample::select_owner(&forge, &watch, &global)?;
    let DataForgeOrigin::Archive(original) = entry.origin() else {
        return Err("an Archive DataForge Entry".into());
    };
    let scope = SourceUses::with_compact_coordinates()
        .observe(SourceInput::Archive(original), InputScope::Payload)?;
    let encrypted = match entry.origin().encryption() {
        SourceEncryption::Encrypted => Some(true),
        SourceEncryption::Unencrypted => Some(false),
        _ => None,
    };
    let source = WitnessInput {
        owner,
        global,
        scope,
        encrypted,
    };
    let (links, slots, scans) = source.check_sdk(&archive, &entry, &forge)?;
    watch
        .check()
        .map_err(|_| "validate Archive after the SDK witness")?;
    print_line(&format!(
        "Mineable Entity SDK source witness: {}; {links} original links, {slots} signature slots, {scans} scan selections",
        identity.join(" ")
    ));
    Ok(())
}

const fn complete(coverage: &CatalogRecordCoverage) -> bool {
    coverage.unreadable_headers.is_empty()
        && coverage.unreadable_bodies.is_empty()
        && coverage.incomplete_fields.is_empty()
}

struct WitnessInput<'source> {
    owner: RecordTree<'source>,
    global: SignatureLayout<'source>,
    scope: SourceScope,
    encrypted: Option<bool>,
}

impl<'source> WitnessInput<'source> {
    fn check_sdk(
        &self,
        archive: &Archive,
        entry: &DataForgeEntry,
        forge: &DataForge<'_>,
    ) -> TestResult<(usize, usize, usize)> {
        let full = self.full_row(archive, entry, forge)?;
        let session = CatalogQuerySession::from_entry(
            archive,
            entry,
            CatalogLanguageSelection::Selected(&[]),
            None,
        )
        .map_err(|_| "prepare the mineable entity SDK session")?;
        let sdk = session
            .parsed(None)
            .map_err(|_| "open the parsed Mineable Entity SDK session")?;
        sdk.with_mineable_entities(
            CatalogRecordSelection::RecordIndex(self.owner.record_index()),
            None,
            |snapshot| -> TestResult<(usize, usize, usize)> {
                assert!(
                    snapshot.build() == archive.build()
                        && matches!(snapshot.availability(), DatasetAvailability::Available)
                        && snapshot.requested_languages().is_empty()
                        && snapshot.available_languages().is_empty()
                        && complete(snapshot.coverage())
                        && complete(snapshot.dependency_coverage()),
                    "the selected owner and its radar dependency are readable in this installed Build"
                );
                let [row] = snapshot.rows() else {
                    return Err("the physical RecordIndex yields one Mineable Entity".into());
                };
                require_marker_inventory(snapshot.source_inventory())?;
                compare_marker_row(&full.row, row)?;
                self.check(row, &full.row, &full.provenance)
            },
        ).map_err(|_| "read the targeted Mineable Entity")?
    }

    fn full_row(
        &self,
        archive: &Archive,
        entry: &DataForgeEntry,
        forge: &DataForge<'_>,
    ) -> TestResult<FullMineable> {
        let index = self.owner.record_index();
        let (mut catalog, summary) =
            read_scoped_full_catalog(archive, entry, forge, index, ENTITY_TYPE)?;
        let rows = proof::rows(&catalog, MINEABLE_ROWS)?;
        let mut selected = rows.iter().enumerate().filter(|(_, row)| {
            row.pointer("/recordIndex/value").and_then(Value::as_u64) == Some(u64::from(index))
        });
        let (position, row) = selected
            .next()
            .ok_or("the Full scope omitted the physical Mineable")?;
        if selected.next().is_some() {
            return Err("the Full scope duplicated the physical Mineable".into());
        }
        let mut origins = Origins::default();
        origins.extend(summary.source_inventory(), std::slice::from_ref(row))?;
        origins.verify_in_document(&catalog)?;
        let row = catalog
            .pointer_mut(MINEABLE_ROWS)
            .and_then(Value::as_array_mut)
            .and_then(|rows| rows.get_mut(position))
            .ok_or("the verified physical Mineable row")?
            .take();
        let provenance = catalog
            .pointer_mut("/provenance")
            .ok_or("the Full Mineable source inventory")?
            .take();
        Ok(FullMineable { row, provenance })
    }

    fn check(
        &self,
        row: &MineableEntity<'_>,
        full: &Value,
        inventory: &Value,
    ) -> TestResult<(usize, usize, usize)> {
        let uses = proof::indexed(inventory, "/uses", "id")?;
        let trace = Trace::of(&self.owner, &uses, &self.scope, self.encrypted);
        let selector = Trace::of(&self.global.tree, &uses, &self.scope, self.encrypted);
        self.check_header(row, full, &trace)?;
        let Some(raw @ Original::Array(components)) = self.owner.field("Components") else {
            return Err("the original Components array".into());
        };
        assert!(
            row.component_slots.value() == Some(&u32::try_from(components.len())?),
            "the SDK retains the original Components slot count"
        );
        trace.check(field(full, "/componentSlots")?, raw, "selector")?;

        let mining = sample::components(components, MINING);
        let radar = sample::components(components, RADAR);
        assert!(
            mining.count() == row.mining.len()
                && !row.mining.is_empty()
                && radar.count() == row.radar.len()
                && !row.radar.is_empty(),
            "all original occurrences of both component families are present"
        );
        let mut links = original::check_mining(
            components,
            &row.mining,
            proof::rows(full, "/mining")?,
            &trace,
        )?;
        let full_radar = proof::rows(full, "/radar")?;
        let mut slots = 0;
        for (index, ((ordinal, raw, original), output)) in sample::components(components, RADAR)
            .zip(&row.radar)
            .enumerate()
        {
            let full = full_radar.get(index).ok_or("the Full radar component")?;
            original::check_component(
                ordinal,
                raw,
                &output.source_position,
                &output.source_type,
                full,
                &trace,
            )?;
            let (base, signatures) = original::radar_base(original, output, full, &trace)?;
            let full_base = field(full, "/properties/value/baseSignatureParams/value")?;
            slots += self.check_scan(base, signatures, full_base, &trace, &selector)?;
            links += 1;
        }
        Ok((links, slots, row.radar.len()))
    }

    fn check_header(
        &self,
        row: &MineableEntity<'_>,
        full: &Value,
        trace: &Trace<'_, 'source>,
    ) -> TestResult {
        assert!(
            row.source.record_index().value() == Some(&self.owner.record_index())
                && row.source.guid().value() == Some(&self.owner.guid())
                && row.source.record_path().value() == Some(&self.owner.record_path()),
            "the selected physical owner retains the original header"
        );
        trace.header(field(full, "/recordIndex")?, "recordIndex", "selector")?;
        trace.header(field(full, "/guid")?, "guid", "payload")
    }

    fn check_scan(
        &self,
        output: &MineableBaseSignature<'_>,
        raw: &Original<'source>,
        full: &Value,
        trace: &Trace<'_, 'source>,
        selector: &Trace<'_, 'source>,
    ) -> TestResult<usize> {
        let Original::Array(signatures) = raw else {
            return Err("the ordered raw Single array".into());
        };
        let projected = output
            .signatures
            .value()
            .ok_or("the ordered SDK signature slots")?;
        assert!(
            projected.len() == signatures.len() && signatures.len() == self.global.width,
            "signature slots remain aligned with the original declared types"
        );
        let full_signatures = field(full, "/signatures")?;
        let full_slots = proof::rows(full_signatures, "/value")?;
        trace.check(full_signatures, raw, "selector")?;
        for (index, (raw, projected)) in signatures.iter().zip(projected).enumerate() {
            let Original::Single(bits) = raw else {
                return Err("the selected signature positions hold Singles".into());
            };
            assert!(
                projected.value().is_some_and(|value| {
                    value.raw_bits() == bits.to_bits()
                        && value.finite().map(f32::to_bits)
                            == bits.is_finite().then(|| bits.to_bits())
                }),
                "each original IEEE Single and its finite view match the same physical signature slot"
            );
            let full = full_slots.get(index).ok_or("the Full signature slot")?;
            trace.check(full, raw, "payload")?;
        }
        let selected = signatures
            .get(self.global.slot)
            .ok_or("raw scan signature slot")?;
        let Original::Single(scan) = selected else {
            return Err("the selected raw scan signature is a Single".into());
        };
        assert!(
            output.scan_signature.value().copied().map(f32::to_bits) == Some(scan.to_bits()),
            "the scan chooses the exact signed bits at the original global Locale position"
        );
        let derived = field(full, "/scanSignature")?;
        trace.check(derived, selected, "payload")?;
        selector.check(derived, self.global.selector()?, "selector")?;
        Ok(signatures.len())
    }
}

struct FullMineable {
    row: Value,
    provenance: Value,
}
