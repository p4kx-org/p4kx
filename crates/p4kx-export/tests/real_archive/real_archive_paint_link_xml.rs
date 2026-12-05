// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::io::Read as _;

use p4kx_assembly::MAX_XML_LOADOUT_LEN;
use p4kx_extraction::cryxml::{SourceDocument, SourceElement, SourceReadOptions};
use p4kx_extraction::{
    Archive, FieldOrigin, InputScope, PhysicalSourceKind, SourceInventory,
    SourceInventorySelection, SourceLocation, SourceUseRole,
};

use crate::real_archive_catalog_table_parity::TestResult;

#[derive(Default)]
struct XmlOperands<'source> {
    conversions: Vec<&'source SourceLocation>,
    selectors: Vec<&'source SourceLocation>,
}

pub(super) fn check_omega_xml(
    archive: &Archive,
    inventory: &SourceInventory,
    link: &FieldOrigin,
) -> TestResult {
    let selected = inventory.select_uses(link.source_uses_refs())?;
    for (index, operands) in xml_operands(&selected)? {
        if operands.conversions.is_empty() {
            continue;
        }
        let entry = archive
            .entries()
            .get(index)
            .ok_or("the original vehicle XML Entry is missing")?;
        if entry.uncompressed_size() > MAX_XML_LOADOUT_LEN {
            return Err("the vehicle XML Entry exceeds the admitted XML size".into());
        }
        let mut bytes = Vec::new();
        archive
            .open_entry_verified(entry)?
            .take(MAX_XML_LOADOUT_LEN + 1)
            .read_to_end(&mut bytes)?;
        if u64::try_from(bytes.len())? != entry.uncompressed_size() {
            return Err("the original vehicle XML Entry extent differs".into());
        }
        if omega_attribute(&bytes, &operands)? {
            return Ok(());
        }
    }
    Err("the exact Omega link omits the original accepted Paint_Omega XML requirement".into())
}

fn xml_operands<'source>(
    selected: &'source SourceInventorySelection<'_>,
) -> TestResult<BTreeMap<usize, XmlOperands<'source>>> {
    let mut candidates: BTreeMap<usize, XmlOperands<'_>> = BTreeMap::new();
    for used in selected.iter_uses() {
        let location = used.location();
        let SourceLocation::Subresource {
            namespace, field, ..
        } = location
        else {
            continue;
        };
        if used.scope() != InputScope::Payload
            || !matches!(namespace.as_str(), "textXmlAttribute" | "cryxmlAttribute")
        {
            continue;
        }
        let role = used.role();
        if !matches!(
            (role, field.as_str()),
            (SourceUseRole::Conversion, "requiredTags" | "value")
                | (SourceUseRole::Selector, "id" | "idRef" | "name")
        ) {
            continue;
        }
        let physical = selected
            .iter_sources()
            .find(|source| source.id() == used.source())
            .ok_or("an XML operand has no original physical source")?;
        let index = match physical.kind() {
            PhysicalSourceKind::ArchiveEntry(entry) => entry.entry_index(),
            PhysicalSourceKind::ArchiveEntryProof(entry) => {
                usize::try_from(entry.entry_index().get())?
            }
            _ => return Err("an XML operand does not name a physical Archive Entry".into()),
        };
        let operands = candidates.entry(index).or_default();
        if role == SourceUseRole::Conversion {
            operands.conversions.push(location);
        } else {
            operands.selectors.push(location);
        }
    }
    Ok(candidates)
}

fn omega_attribute(bytes: &[u8], operands: &XmlOperands<'_>) -> TestResult<bool> {
    let document = SourceDocument::parse(bytes, SourceReadOptions::default())?;
    if document.is_lossy() {
        return Err("the original vehicle XML Entry has lossy decoded strings".into());
    }
    let mut nodes = vec![document.root()];
    while let Some(node) = nodes.pop() {
        if let Some(name) = omega_attribute_name(node, &operands.selectors) {
            for attribute in node.attributes() {
                if attribute.name().eq_ignore_ascii_case(name)
                    && attribute
                        .value()
                        .split_whitespace()
                        .any(|tag| tag.eq_ignore_ascii_case("Paint_Omega"))
                    && SourceLocation::xml_attribute(attribute.position(), name)
                        .is_some_and(|location| operands.conversions.contains(&&location))
                {
                    return Ok(true);
                }
            }
        }
        nodes.extend(node.elements());
    }
    Ok(false)
}

fn omega_attribute_name(
    node: SourceElement<'_>,
    selectors: &[&SourceLocation],
) -> Option<&'static str> {
    if node.name().eq_ignore_ascii_case("ItemPort")
        || cites_selector(node, "id", selectors, |value| !value.is_empty())
    {
        return Some("requiredTags");
    }
    if node.name().eq_ignore_ascii_case("Elem")
        && cites_selector(node, "name", selectors, |value| {
            value.eq_ignore_ascii_case("requiredTags")
        })
        && cites_selector(node, "idRef", selectors, |value| !value.is_empty())
    {
        return Some("value");
    }
    None
}

fn cites_selector(
    node: SourceElement<'_>,
    field: &str,
    selectors: &[&SourceLocation],
    matches_value: impl Fn(&str) -> bool,
) -> bool {
    node.attributes().any(|attribute| {
        attribute.name().eq_ignore_ascii_case(field)
            && matches_value(attribute.value())
            && SourceLocation::xml_attribute(attribute.position(), field)
                .is_some_and(|location| selectors.contains(&&location))
    })
}

#[test]
fn omega_link_requires_the_cited_original_port_attribute() -> TestResult {
    let patch = br#"<Vehicle><Modification><Elems>
        <Elem idRef="livery" name="requiredTags" value="Paint_Omega"/>
        <Elem idRef="livery" name="portTags" value="Paint_Omega"/>
        <Elem idRef="livery" name="requiredTags" value="Paint_Omega"/>
    </Elems></Modification></Vehicle>"#;
    let locations = fixture_assignment_coordinates(patch)?;
    let [
        id,
        name,
        value,
        decoy_id,
        decoy_name,
        decoy_value,
        sibling_id,
        sibling_name,
        _,
    ] = locations.as_slice()
    else {
        return Err("the fixture needs the accepted assignment and both decoys".into());
    };
    let controls = [
        (value, vec![id, name], true, "the cited assignment"),
        (value, vec![id], false, "the missing name selector"),
        (value, vec![name], false, "the missing idRef selector"),
        (value, vec![id, sibling_name], false, "the sibling name"),
        (value, vec![sibling_id, name], false, "the sibling idRef"),
        (
            decoy_value,
            vec![decoy_id, decoy_name],
            false,
            "the same tag assigned to portTags",
        ),
    ];
    for (conversion, selectors, expected, description) in controls {
        let operands = XmlOperands {
            conversions: vec![conversion],
            selectors,
        };
        assert_eq!(
            omega_attribute(patch, &operands)?,
            expected,
            "incorrect verdict for {description}"
        );
    }
    Ok(())
}

fn fixture_assignment_coordinates(patch: &[u8]) -> TestResult<Vec<SourceLocation>> {
    let original = SourceDocument::parse(patch, SourceReadOptions::default())?;
    let assignments = original
        .root()
        .elements()
        .flat_map(SourceElement::elements)
        .flat_map(SourceElement::elements);
    Ok(assignments
        .flat_map(SourceElement::attributes)
        .map(|attribute| {
            SourceLocation::xml_attribute(attribute.position(), attribute.name())
                .ok_or("the fixture assignment has no original coordinate")
        })
        .collect::<Result<Vec<_>, _>>()?)
}

#[test]
fn omega_link_requires_the_cited_patch_donor_id() -> TestResult {
    let patch = br#"<Modifications>
        <Attributes id="accepted" requiredTags="Paint_Omega"/>
        <Attributes id="other" requiredTags="Paint_Omega"/>
    </Modifications>"#;
    let original = SourceDocument::parse(patch, SourceReadOptions::default())?;
    let locations = original
        .root()
        .elements()
        .flat_map(SourceElement::attributes)
        .map(|attribute| {
            SourceLocation::xml_attribute(attribute.position(), attribute.name())
                .ok_or("the patch donor fixture attribute has no original coordinate")
        })
        .collect::<Result<Vec<_>, _>>()?;
    let [accepted_id, accepted_requirement, other_id, _] = locations.as_slice() else {
        return Err("the patch needs the nominated and unused donor".into());
    };
    for (id, expected) in [(accepted_id, true), (other_id, false)] {
        let operands = XmlOperands {
            conversions: vec![accepted_requirement],
            selectors: vec![id],
        };
        assert_eq!(
            omega_attribute(patch, &operands)?,
            expected,
            "the cited donor requirement and ID selector must belong to the same original node",
        );
    }
    Ok(())
}
