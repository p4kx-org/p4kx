// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_dataforge::RECORD_XML_NAMESPACE;
use p4kx_testkit::{DataForgeBuilder, TestRecord, TestStruct, TestType, TestValue};

use super::{Mode, SAMPLE, TestResult};

#[test]
fn original_record_name_round_trips_independently_of_the_type_and_name_field() -> TestResult {
    const NAME: &str = "Item.MiXeD.v2-foo_BAR:α 9 & <X> \"Quoted\" 'A'\tB\nC\rD";
    let builder = DataForgeBuilder::new()
        .structure(TestStruct::new("Item").field("name", TestType::String))
        .record(
            TestRecord::new(SAMPLE, "Item", NAME, "items/different.xml")
                .value("name", TestValue::text("Display name")),
        );
    let element = super::first_xml(&builder, Mode::Wrapped(1))?;
    let wrapped = format!("<records xmlns:p4kx=\"{RECORD_XML_NAMESPACE}\">{element}</records>");
    for text in [
        super::first_xml(&builder, Mode::Document)?,
        super::first_xml(&builder, Mode::Element(0))?,
        wrapped,
    ] {
        let document = roxmltree::Document::parse(&text)?;
        let item = document
            .descendants()
            .find(|node| node.has_tag_name("Item"))
            .ok_or("missing Item")?;
        assert_eq!(item.attribute((RECORD_XML_NAMESPACE, "name")), Some(NAME));
        let display = item
            .attributes()
            .find(|attribute| attribute.namespace().is_none() && attribute.name() == "name")
            .ok_or("missing name field")?;
        assert_eq!(display.value(), "Display name");
        assert_eq!(item.attribute("path"), Some("items/different"));
    }
    Ok(())
}
