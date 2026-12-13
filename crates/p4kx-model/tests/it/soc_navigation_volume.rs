// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_cryxml::SourceAttributePosition;
use p4kx_model::{SocEntityFile, SocNavigationVolume, SocSourceValue};
use p4kx_testkit::{CryXmlByteOrder, CryXmlSignature, TestChunkFile, TestElement};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn navigation_keeps_own_outline_positions_without_area_segments() -> TestResult {
    let xml = br#"<Entities xmlns:x="urn:other"><Entity Pos="10,20,30">
        <Other/><NavigationVolume Version="8" Exclusion="1" Height="11"
          MinAABB="-5,0,0" MaxAABB="1,5,11">
          <Shape/><Shape><x:Vertex/><Vertex Pos="1,2,3"/><Vertex Pos="NaN,2,3"/><Vertex/></Shape>
        </NavigationVolume>
        <x:NavigationVolume/><NavigationVolume Exclusion="0" Version="-1" Height="inf" MinAABB="1,2">
          <UnknownShape/>
        </NavigationVolume>
    </Entity></Entities>"#;
    let bytes = TestChunkFile::crch().chunk(0x0004, 3, xml.to_vec()).bytes();
    let file = SocEntityFile::parse(&bytes)?;
    let chunk = file.entity_chunks().next().ok_or("entity chunk")??;
    let entity = chunk.entities().next().ok_or("entity")?;
    assert_eq!(entity.area_components().count(), 0, "no parallel area");
    let mut volumes = entity.navigation_volumes();
    let first = volumes.next().ok_or("first volume")?;
    assert_eq!(first.ordinal(), 1, "physical volume slot");
    assert_eq!(first.version(), SocSourceValue::Present(8), "version");
    assert_eq!(
        first.exclusion(),
        SocSourceValue::Present(true),
        "exclusion"
    );
    assert_eq!(first.height(), SocSourceValue::Present(11.0), "height");
    assert_eq!(
        first.minimum(),
        SocSourceValue::Present([-5., 0., 0.]),
        "minimum"
    );
    assert_eq!(
        first.maximum(),
        SocSourceValue::Present([1., 5., 11.]),
        "maximum"
    );
    check_shapes(first, xml)?;
    let other = volumes.next().ok_or("second volume")?;
    assert_eq!(other.ordinal(), 3, "foreign volume excluded");
    assert_eq!(
        other.exclusion(),
        SocSourceValue::Present(false),
        "explicit false"
    );
    assert_eq!(other.version(), SocSourceValue::Invalid, "negative version");
    assert_eq!(other.height(), SocSourceValue::Invalid, "nonfinite height");
    assert_eq!(other.minimum(), SocSourceValue::Invalid, "short vector");
    assert_eq!(other.maximum(), SocSourceValue::Absent, "missing bound");
    assert_eq!(other.shapes().count(), 0, "unknown geometry remains raw");
    assert_eq!(
        other
            .element()
            .elements()
            .next()
            .ok_or("future shape")?
            .name(),
        "UnknownShape",
        "original payload"
    );
    assert!(volumes.next().is_none(), "only direct unqualified volumes");
    Ok(())
}

#[test]
fn conflicting_area_points_and_duplicate_binary_attributes_remain_distinct() -> TestResult {
    let xml = conflicting_outlines();
    let bytes = TestChunkFile::crch().chunk(0x0004, 3, xml).bytes();
    let file = SocEntityFile::parse(&bytes)?;
    let chunk = file.entity_chunks().next().ok_or("entity chunk")??;
    let mut entities = chunk.entities();
    let entity = entities.next().ok_or("two declarations")?;
    let volume = entity.navigation_volumes().next().ok_or("volume")?;
    assert_eq!(
        volume.exclusion(),
        SocSourceValue::Invalid,
        "duplicate flag"
    );
    assert_eq!(
        volume.element().attributes().count(),
        2,
        "both flags accessible"
    );
    let vertex = volume
        .shapes()
        .next()
        .ok_or("shape")?
        .vertices()
        .next()
        .ok_or("vertex")?;
    assert_eq!(
        vertex.position(),
        SocSourceValue::Present([1., 2., 3.]),
        "navigation outline"
    );
    let area_point = entity
        .area_components()
        .next()
        .ok_or("area")?
        .segments()
        .next()
        .ok_or("segment")?
        .outline_points()
        .next()
        .ok_or("point")?;
    assert_eq!(
        area_point.position(),
        SocSourceValue::Present([9., 9., 9.]),
        "area outline"
    );
    assert_eq!(
        entities
            .next()
            .ok_or("area only")?
            .navigation_volumes()
            .count(),
        0,
        "area alone declares no navigation volume"
    );
    Ok(())
}

fn check_shapes(first: SocNavigationVolume<'_>, xml: &[u8]) -> TestResult {
    let mut shapes = first.shapes();
    assert_eq!(
        shapes.next().ok_or("empty shape")?.vertices().count(),
        0,
        "empty outline retained"
    );
    let shape = shapes.next().ok_or("second shape")?;
    assert_eq!(shape.ordinal(), 1, "physical shape slot");
    let mut vertices = shape.vertices();
    let point = vertices.next().ok_or("first vertex")?;
    assert_eq!(point.ordinal(), 1, "foreign element keeps its slot");
    assert_eq!(
        point.position(),
        SocSourceValue::Present([1., 2., 3.]),
        "local coordinates"
    );
    let position = point
        .element()
        .attributes()
        .next()
        .ok_or("source attribute")?;
    let SourceAttributePosition::Text(span) = position.position() else {
        return Err("expected original XML span".into());
    };
    assert_eq!(
        xml.get(span.clone()),
        Some(br#"Pos="1,2,3""#.as_slice()),
        "exact source spelling"
    );
    assert_eq!(
        vertices.next().ok_or("bad vertex")?.position(),
        SocSourceValue::Invalid,
        "nonfinite point"
    );
    assert_eq!(
        vertices.next().ok_or("empty vertex")?.position(),
        SocSourceValue::Absent,
        "missing point"
    );
    Ok(())
}

fn conflicting_outlines() -> Vec<u8> {
    let area = TestElement::new("AreaComponent").child(
        TestElement::new("Segment")
            .attribute("Type", "Shape")
            .child(
                TestElement::new("Points")
                    .child(TestElement::new("Point").attribute("Pos", "9,9,9")),
            ),
    );
    let volume = TestElement::new("NavigationVolume")
        .attribute("Exclusion", "1")
        .attribute("Exclusion", "0")
        .child(
            TestElement::new("Shape").child(TestElement::new("Vertex").attribute("Pos", "1,2,3")),
        );
    TestElement::new("Entities")
        .child(TestElement::new("Entity").child(area).child(volume))
        .child(TestElement::new("Entity").child(TestElement::new("AreaComponent")))
        .to_cryxml(CryXmlSignature::CryXmlB, CryXmlByteOrder::Little)
}
