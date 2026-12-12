// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeSet;

use p4kx_export::StarmapTraversalBudget;
use p4kx_export::catalog_queries::shops::{
    ResolutionStatus, ShopInventoryResolution, ShopRegistrySelection, ShopResolutionSelection,
    read_shop_inventory_resolutions,
};
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, DatasetAvailability,
};
use p4kx_extraction::{Archive, cryxml, find_entry};

use super::super::{equipment_input::with_archive, scoped_rows_digest};
use super::{REGISTRY, check_key_marker, check_located};
use crate::real_archive_catalog_table_parity::{TestResult, require_marker_inventory, wire_row};
use crate::real_archive_verification::print_line;

#[test]
#[ignore = "real Archive: nominate one physical Shop from original scope outside the measured query"]
fn nominate_located_shop_from_original_archive() -> TestResult {
    with_archive(nominate)
}

fn nominate(archive: &Archive) -> TestResult {
    let candidates = registry_candidates(archive)?;
    let session = CatalogQuerySession::open(archive, CatalogLanguageSelection::Selected(&[]), None)
        .map_err(|_| "open a reusable DataForge session for Shop nomination")?;
    let parsed = session
        .parsed(None)
        .map_err(|_| "parse the DataForge session")?;
    for (position, (selection, key)) in candidates.iter().enumerate() {
        let snapshot = parsed
            .read_shop(*selection, StarmapTraversalBudget::default(), None)
            .map_err(|_| "read the nominated original Shop candidate")?;
        require_marker_inventory(&snapshot.source_inventory)?;
        if snapshot.build.as_ref() != archive.build()
            || snapshot.selection != *selection
            || !matches!(snapshot.availability, DatasetAvailability::Available)
            || !snapshot.coverage.registry_complete
        {
            return Err(
                "the selected Shop does not retain a conclusive original registry identity".into(),
            );
        }
        let Some(shop) = &snapshot.row else { continue };
        if shop.registry.key.value() != Some(key) {
            return Err("the admitted Shop key differs from the original registry node".into());
        }
        if shop.starmap_object_guid.value().is_none()
            || shop
                .item_guids
                .value()
                .is_none_or(|items| items.as_slice().is_empty())
        {
            continue;
        }
        check_located(&snapshot, shop)?;
        check_key_marker(archive, &snapshot, shop)?;
        let rows = [wire_row(shop)?];
        let digest = scoped_rows_digest(&rows)?;
        print_line(&format!(
            "original located Shop nomination entryIndex={} nodeIndex={} checked={} candidates={} digest={digest}",
            selection.entry_index,
            selection.node_index,
            position + 1,
            candidates.len(),
        ));
        return Ok(());
    }
    Err("none of the resolved original Shop candidates proved both a Starmap link and nonempty inventory".into())
}

fn registry_candidates(archive: &Archive) -> TestResult<Vec<(ShopRegistrySelection, String)>> {
    use std::io::Read as _;

    let resolution = read_shop_inventory_resolutions(archive, ShopResolutionSelection::All, None)
        .map_err(|_| "observe original Shop registry and inventory resolutions")?;
    require_marker_inventory(&resolution.source_inventory)?;
    if resolution.build.as_ref() != archive.build()
        || !matches!(resolution.availability, DatasetAvailability::Available)
        || !resolution.coverage.registry_complete
        || resolution.coverage.discovery.as_ref().is_none_or(|scope| {
            !scope.declarations_complete || !scope.inventory_directory.source_set_complete()
        })
    {
        return Err(
            "the original Shop registry and compatibility inventory survey must be conclusive"
                .into(),
        );
    }
    let mut keys = BTreeSet::new();
    for row in resolution.rows.iter().filter(|row| unique_inventory(row)) {
        let key = row
            .shop_key()
            .value()
            .ok_or("resolved Shop has its original key")?;
        keys.insert(key.as_str());
    }
    let entry = find_entry(archive, REGISTRY).ok_or("original Shop registry Entry")?;
    let entry_index = u32::try_from(entry.index())?;
    let mut bytes = Vec::new();
    archive
        .open_entry_verified(entry)?
        .reject_overlong()
        .read_to_end(&mut bytes)?;
    let nodes = registry_nodes(&bytes)?;
    let physical = nodes
        .iter()
        .map(|(_, key)| key.as_str())
        .collect::<BTreeSet<_>>();
    if !keys.is_subset(&physical) {
        return Err("a resolved Shop key lacks an original registry node".into());
    }
    let mut selected: Vec<_> = nodes
        .into_iter()
        .filter(|(_, key)| keys.contains(key.as_str()))
        .map(|(node, key)| (ShopRegistrySelection::new(entry_index, node), key))
        .collect();
    selected.sort_by(|(_, left), (_, right)| left.cmp(right));
    Ok(selected)
}

fn registry_nodes(bytes: &[u8]) -> TestResult<Vec<(u32, String)>> {
    match cryxml::read(bytes)? {
        cryxml::Xml::CryXml(document) => Ok(document
            .root()
            .children()
            .filter(|node| node.name().eq_ignore_ascii_case("LayerBackups"))
            .flat_map(cryxml::Element::children)
            .filter(|node| node.name().eq_ignore_ascii_case("LayerBackup"))
            .flat_map(cryxml::Element::children)
            .filter(|node| node.name().eq_ignore_ascii_case("ShopBackups"))
            .flat_map(cryxml::Element::children)
            .filter(|node| node.name().eq_ignore_ascii_case("ShopBackup"))
            .filter_map(|node| {
                let id = node
                    .attributes()
                    .find(|field| field.name().eq_ignore_ascii_case("ID"))?;
                Some((node.index(), normalize_key(id.value())))
            })
            .collect()),
        cryxml::Xml::Text(bytes) => {
            let text = std::str::from_utf8(bytes)?.trim_start_matches('\u{feff}');
            cryxml::check_text_depth(text)?;
            let document = roxmltree::Document::parse(text)?;
            Ok(document
                .root_element()
                .children()
                .filter(|node| node.tag_name().name().eq_ignore_ascii_case("LayerBackups"))
                .flat_map(|node| node.children())
                .filter(|node| node.tag_name().name().eq_ignore_ascii_case("LayerBackup"))
                .flat_map(|node| node.children())
                .filter(|node| node.tag_name().name().eq_ignore_ascii_case("ShopBackups"))
                .flat_map(|node| node.children())
                .filter(|node| node.tag_name().name().eq_ignore_ascii_case("ShopBackup"))
                .filter_map(|node| {
                    let id = node
                        .attributes()
                        .find(|field| field.name().eq_ignore_ascii_case("ID"))?;
                    Some((node.id().get(), normalize_key(id.value())))
                })
                .collect())
        }
    }
}

fn normalize_key(id: &str) -> String {
    id.split(',')
        .map(str::trim)
        .collect::<Vec<_>>()
        .join(",")
        .to_ascii_lowercase()
}

#[test]
fn original_registry_node_coordinates_remain_format_specific() -> TestResult {
    use p4kx_testkit::{CryXmlByteOrder, CryXmlSignature, TestElement};

    let xml = br#"<BackupData><LayerBackups><LayerBackup><ShopBackups><shopbackup id=" A, B "/></ShopBackups></LayerBackup></LayerBackups><ShopBackup ID="ignored"/></BackupData>"#;
    let binary = TestElement::new("BackupData")
        .child(
            TestElement::new("LayerBackups").child(
                TestElement::new("LayerBackup").child(
                    TestElement::new("ShopBackups")
                        .child(TestElement::new("shopbackup").attribute("id", " A, B ")),
                ),
            ),
        )
        .child(TestElement::new("ShopBackup").attribute("ID", "ignored"))
        .to_cryxml(CryXmlSignature::CryXmlB, CryXmlByteOrder::Little);
    assert_eq!(
        registry_nodes(xml)?,
        vec![(5, "a,b".into())],
        "text uses the element's parser node index"
    );
    assert_eq!(
        registry_nodes(&binary)?,
        vec![(4, "a,b".into())],
        "CryXml uses the original node table index"
    );
    Ok(())
}

fn unique_inventory(row: &ShopInventoryResolution) -> bool {
    row.status().value() == Some(&ResolutionStatus::Resolved)
        && row.status().origin().source_set_complete()
        && row.physical_targets().origin().source_set_complete()
        && matches!(
            row.physical_targets().value().map(Vec::as_slice),
            Some([target]) if target.value().is_some()
        )
}
