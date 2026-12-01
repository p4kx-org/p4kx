// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_assembly::PaintTagIndex;
use p4kx_extraction::{SourceUses, TagTree};

use super::{PaintOwner, ShipPaintMatches};
use crate::guid_text::CatalogGuid;
use crate::paint_port::{
    PaintPort, RecordPaintInputs, RecordPaintPort, VehicleFacts, VehiclePorts,
};

#[test]
fn shared_guid_and_equal_ports_preserve_physical_compatibility()
-> Result<(), Box<dyn std::error::Error>> {
    let guid = CatalogGuid("00000000-0000-0000-0000-000000000001".parse()?);
    let group = ShipPaintMatches::read(&[
        vehicle(11, guid, "alpha"),
        vehicle(12, guid, "beta"),
        vehicle(13, guid, "alpha"),
    ])?;
    let tree = TagTree::default();
    let tags = PaintTagIndex::new(&tree);
    let mut alpha = Vec::new();
    group.visit_fit_with_witnesses(&["ALPHA"], &[], &tags, |witness| {
        alpha.push(witness.owner);
        Ok(())
    })?;
    alpha.sort_unstable_by_key(|owner| owner.record_index);
    assert_eq!(
        alpha,
        [
            PaintOwner {
                record_index: 11,
                guid
            },
            PaintOwner {
                record_index: 13,
                guid
            },
        ],
        "both physical ships sharing an admitting group retain their owners"
    );
    let mut beta = Vec::new();
    group.visit_fit_with_witnesses(&["beta"], &[], &tags, |witness| {
        beta.push(witness.owner);
        Ok(())
    })?;
    assert_eq!(
        beta,
        [PaintOwner {
            record_index: 12,
            guid
        }],
        "another ship with that GUID has its own compatibility decision"
    );
    Ok(())
}

fn vehicle(record_index: u32, guid: CatalogGuid, required: &str) -> VehicleFacts {
    let sources = SourceUses::new();
    VehicleFacts {
        source_record_index: Some(record_index),
        ship: guid,
        guid_origin: sources.origin(&[], false),
        record: RecordPaintInputs {
            ports: vec![RecordPaintPort {
                ordinal: 0,
                value: PaintPort::new(None, Some(required)),
                origin: sources.origin(&[], false),
            }],
            tags: None,
        },
        implementation: VehiclePorts::default(),
    }
}
