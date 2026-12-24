// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::marker_projection::project_full_value;
use crate::sdk_fixture_catalogs::assert_marker_inventory;
use crate::sdk_marker_values as markers;
use p4kx_export::CatalogPublicationMode;
use p4kx_export::catalog_queries::equipment::EquipmentValues;
use p4kx_export::catalog_queries::{
    AttachmentAxisOptionStatus, CatalogLanguageSelection, CatalogQuerySession,
    CatalogRecordSelection, ItemPort, ItemPortContainer, ItemPortSnapshot,
};
use p4kx_extraction::{
    Archive, DataForgeEntry, EvidenceMode, Filter, Language, SourceInventory, SourceValueState,
};
use p4kx_testkit::TestEntry;
use serde_json::Value;

use super::{Layout, OWNER, PORTS, TestResult, common, proof};
use crate::canonical_header::wire::Wire;

#[test]
fn port_values_keep_axis_membership_failed_labels_and_localized_names() -> TestResult {
    for layout in [Layout::Localized, Layout::Unreadable] {
        let (_folder, archive) = common::open_bytes_with_entries(
            super::database(layout).build(),
            common::DcbOrigin::Encrypted,
            [TestEntry::stored(
                Language::French.global_ini_path(),
                b"fixture_port_display=Point de fixation\n",
            )],
        )?;
        let session = CatalogQuerySession::open(
            &archive,
            CatalogLanguageSelection::Selected(&[Language::French]),
            None,
        )?;
        let parsed = session.parsed(None)?;
        let selection = CatalogRecordSelection::Guid(common::guid(OWNER).parse()?);
        parsed
            .values_only()
            .with_item_ports(selection, None, |view| -> TestResult {
                check_port_values(&view, layout)?;
                parsed.with_item_ports(selection, None, |checked| -> TestResult {
                    markers::check(&checked.rows, &view.rows)?;
                    markers::check(&checked.public_names, &view.public_names)
                })?
            })??;
    }
    Ok(())
}

fn check_port_values(
    view: &EquipmentValues<'_, ItemPortContainer<'_>>,
    layout: Layout,
) -> TestResult {
    use AttachmentAxisOptionStatus::{Declared, Undeclared};
    let [owner] = view.rows.as_slice() else {
        return Err("one port container".into());
    };
    let [mount, future] = owner.ports().value().ok_or("port slots")?.as_slice() else {
        return Err("both physical port slots".into());
    };
    let mount = mount.value().ok_or("first port")?;
    let future = future.value().ok_or("second port")?;
    let axis = mount.alignment_axis_option_status().ok_or("mount axis")?;
    assert_eq!(axis.value(), Some(&Declared), "known axis label");
    assert_eq!(
        axis.origin().evidence_mode(),
        EvidenceMode::ValuesOnly,
        "unassessed axis"
    );
    if matches!(layout, Layout::Localized) {
        assert_eq!(
            future
                .alignment_axis_option_status()
                .and_then(|status| status.value()),
            Some(&Undeclared),
            "readable axis outside the declared options"
        );
        let reference = mount.display_name().value().ok_or("port name reference")?;
        let name = view.public_name(reference).ok_or("selected public name")?;
        assert_eq!(
            name.key().value().copied(),
            Some(super::PORT_KEY),
            "port text key"
        );
        let french = name
            .translations()
            .value()
            .and_then(|texts| texts.get("fr"))
            .ok_or("French name")?;
        assert_eq!(
            french.source_text.value().map(std::borrow::Cow::as_ref),
            Some("Point de fixation"),
            "selected translation"
        );
    } else {
        assert_eq!(
            future.alignment_axis().state(),
            SourceValueState::Unreadable,
            "malformed enum field"
        );
        assert!(
            future.alignment_axis_option_status().is_none(),
            "no fabricated membership"
        );
    }
    Ok(())
}

#[test]
fn public_axis_status_matches_record_values_and_original_enum_membership() -> TestResult {
    use AttachmentAxisOptionStatus::{Declared, Undeclared};
    use SourceValueState::{Absent, Present, Unreadable};

    for (layout, statuses, labels) in [
        (
            Layout::Complete,
            [Some(Declared), Some(Undeclared)],
            [Present, Present],
        ),
        (Layout::Absent, [None, None], [Absent, Absent]),
        (
            Layout::Unreadable,
            [Some(Declared), None],
            [Present, Unreadable],
        ),
    ] {
        for (origin, marker) in [
            (common::DcbOrigin::Plain, Some(false)),
            (common::DcbOrigin::Encrypted, Some(true)),
            (common::DcbOrigin::Unknown, None),
        ] {
            let (_folder, archive) = common::open(&super::database(layout), origin)?;
            let entry = DataForgeEntry::read(&archive)?;
            let catalog = canonical(&archive)?;
            let [expected] = proof::rows(&catalog, PORTS)? else {
                return Err("one selected physical port-container row".into());
            };
            check_original_axis_memberships(&catalog, expected)?;
            let mut marker_row = expected.clone();
            project_full_value(&mut marker_row)?;
            CatalogQuerySession::from_entry(
                &archive,
                &entry,
                CatalogLanguageSelection::Selected(&[]),
                None,
            )?
            .with_item_ports(
                CatalogRecordSelection::Guid(common::guid(OWNER).parse()?),
                None,
                |snapshot| visit_axes(&snapshot, &marker_row, statuses, labels, marker),
            )??;
            proof::closure(&catalog)?;
        }
    }
    Ok(())
}

fn canonical(archive: &Archive) -> TestResult<Value> {
    let filter = Filter::parse("*align_owner*")?;
    let mut options = common::options();
    options.filter = Some(&filter);
    options.publication_mode = CatalogPublicationMode::DiagnosticPartial;
    let built = p4kx_export::build_catalog(archive, options.with_full_provenance())?;
    Ok(serde_json::from_slice(built.json())?)
}

fn check_original_axis_memberships(catalog: &Value, row: &Value) -> TestResult {
    for slot in proof::rows(row, "/ports/value")? {
        let status = proof::at(slot, "/value/attachAxesToAlign/optionStatus")?;
        if status.is_null() {
            continue;
        }
        let field = match proof::at(status, "/value")?.as_str() {
            Some("declared") => "optionName",
            Some("undeclared") => "optionNames",
            _ => return Err("unrecognized original enum status".into()),
        };
        let observed = proof::uses(catalog, status)?;
        assert!(
            observed.iter().any(|entry| entry
                .pointer("/location/namespace")
                .and_then(Value::as_str)
                == Some("dataforgeEnum")
                && entry.pointer("/location/field").and_then(Value::as_str) == Some(field)),
            "original enum membership reads {field}"
        );
    }
    Ok(())
}

fn visit_axes(
    snapshot: &ItemPortSnapshot<'_>,
    expected: &Value,
    statuses: [Option<AttachmentAxisOptionStatus>; 2],
    labels: [SourceValueState; 2],
    marker: Option<bool>,
) -> TestResult {
    assert_marker_inventory(&snapshot.source_inventory);
    let [container] = snapshot.rows.as_slice() else {
        return Err("one selected physical port-container row".into());
    };
    let ports = container.ports().value().ok_or("readable ordered ports")?;
    let expected = proof::rows(expected, "/ports/value")?;
    assert_eq!(ports.len(), 2, "retain both original physical port slots");
    assert_eq!(ports.len(), expected.len(), "canonical slot count agrees");
    let cases = ports
        .iter()
        .zip(expected)
        .zip(statuses.into_iter().zip(labels));
    for (ordinal, ((cell, expected), (status, label))) in cases.enumerate() {
        let port = cell.value().ok_or("readable original physical port slot")?;
        let axis = proof::at(expected, "/value/attachAxesToAlign")?;
        let wire = Wire::new(axis, &snapshot.source_inventory);
        wire.field("label")?.leaf(port.alignment_axis())?;
        assert_eq!(port.alignment_axis().state(), label, "axis label {ordinal}");
        visit_membership(port, axis, &snapshot.source_inventory, status, marker)?;
    }
    Ok(())
}

fn visit_membership(
    port: &ItemPort<'_>,
    canonical: &Value,
    inventory: &SourceInventory,
    expected: Option<AttachmentAxisOptionStatus>,
    marker: Option<bool>,
) -> TestResult {
    let status = port.alignment_axis_option_status();
    assert_eq!(status.is_some(), expected.is_some(), "axis status presence");
    if let Some(status) = status {
        assert_eq!(status.value(), expected.as_ref(), "typed axis membership");
        assert_eq!(
            status.origin().contains_encrypted_source(),
            marker,
            "axis membership origin"
        );
        assert!(
            status.origin().source_uses_refs().is_empty(),
            "the public enum membership exposes its encryption marker"
        );
        Wire::new(canonical, inventory)
            .field("optionStatus")?
            .leaf(status)?;
    } else {
        assert!(
            proof::at(canonical, "/optionStatus")?.is_null(),
            "unavailable axis label has no invented membership"
        );
    }
    Ok(())
}
