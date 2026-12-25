// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use super::{RetainedLocation, TestResult, subresource, verify_roles};
use crate::source_use::{InputScope, SourceUseRole};
use crate::{SourceInput, SourceUses};

#[test]
fn physical_xml_sites_keep_exact_ids_and_inline_positions() -> TestResult {
    let uses = SourceUses::with_compact_coordinates();
    let scope = uses.observe(SourceInput::Unknown, InputScope::Payload)?;
    for (location, expected) in [
        (subresource("cryxmlNode", &[0], "$name"), "c2:u0ppynnA"),
        (subresource("cryxmlNode", &[1], "$node"), "c2:u0ppynoB"),
        (
            subresource("cryxmlAttribute", &[0, 64], "name"),
            "c2:u0ppyaiA.BA",
        ),
        (
            subresource("textXmlElement", &[63, 64], "$children"),
            "c2:u0ppyec_.BA",
        ),
        (
            subresource("textXmlAttribute", &[5, 70], "skipPart"),
            "c2:u0ppytsF.BG",
        ),
        (
            subresource("textXmlElement", &[1, u64::MAX], "$attributes"),
            "c2:u0ppyeaB.P__________",
        ),
    ] {
        let payload = scope.at(location.clone(), SourceUseRole::Payload)?;
        assert_eq!(payload.reference().as_str(), expected, "physical XML key");
        let RetainedLocation::Xml(site) = &payload.description().location else {
            return Err("physical XML requires inline coordinates".into());
        };
        assert!(site.is_inline_physical(), "the site owns no heap buffers");
        verify_roles(&uses, &scope, &location, true)?;
    }
    Ok(())
}

#[test]
fn unsupported_physical_xml_sites_keep_their_original_coordinates() -> TestResult {
    let uses = SourceUses::with_compact_coordinates();
    let scope = uses.observe(SourceInput::Unknown, InputScope::Payload)?;
    let overflow = u64::from(u32::MAX) + 1;
    for location in [
        subresource("cryxmlNode", &[overflow], "$name"),
        subresource("cryxmlNode", &[1, 2], "$node"),
        subresource("cryxmlAttribute", &[0, overflow], "name"),
        subresource("cryxmlAttribute", &[overflow, 0], "name"),
        subresource("cryxmlAttribute", &[1], "name"),
        subresource("textXmlElement", &[12, 11], "$children"),
        subresource("textXmlAttribute", &[4, 4], "name"),
        subresource("textXmlAttribute", &[1, 2, 3], "skipPart"),
        subresource("cryxmlAttribute", &[1, 2], "nämé"),
        subresource("CryxmlNode", &[1], "$name"),
    ] {
        verify_roles(&uses, &scope, &location, false)?;
    }
    Ok(())
}
