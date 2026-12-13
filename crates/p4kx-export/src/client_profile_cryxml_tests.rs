// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_testkit::{CryXmlByteOrder, CryXmlSignature, TestElement};
use serde_json::Value;

use super::{TestResult, VR, at, coordinate, location, rows};

pub(super) fn profile() -> Vec<u8> {
    fn setting(value: &str) -> TestElement {
        TestElement::new("Attr")
            .attribute("name", "fixture_setting")
            .attribute("value", value)
    }

    TestElement::new("Attributes")
        .child(setting("001.50"))
        .child(setting("").content("raw&unchanged"))
        .to_cryxml(CryXmlSignature::CryXmlB, CryXmlByteOrder::Little)
}

pub(super) fn verify(report: &Value, document: &Value) -> TestResult {
    assert_eq!(
        at(document, "/kind")?,
        "virtualReality",
        "the VR kind is explicit"
    );
    assert_eq!(at(document, "/requestedPath")?, VR, "canonical VR path");
    let [entry] = rows(document, "/candidates")? else {
        return Err("one physical candidate for VR".into());
    };
    let [_, first, second] = rows(document, "/elements")? else {
        return Err("both authored CryXml settings".into());
    };
    for (element, node, slot, expected) in [(first, "1", "1", "001.50"), (second, "2", "3", "")] {
        assert_eq!(
            at(element, "/declarations/0/value/value/value")?,
            "fixture_setting",
            "duplicate CryXml names survive"
        );
        let property = at(element, "/declarations/1/value")?;
        assert_eq!(
            at(property, "/value/value")?,
            expected,
            "exact CryXml value"
        );
        assert!(
            at(property, "/lexeme")?.is_null(),
            "there is no alternate spelling"
        );
        let span = location("cryxmlAttribute", &[node, slot], "value");
        coordinate(
            report,
            entry,
            at(property, "/value")?,
            true,
            "payload",
            &span,
        )?;
    }
    let content = at(second, "/content/0/value")?;
    assert_eq!(
        at(content, "/value")?,
        "raw&unchanged",
        "original CryXml content"
    );
    let span = location("cryxmlContent", &["2"], "$content");
    coordinate(report, entry, content, true, "payload", &span)
}
