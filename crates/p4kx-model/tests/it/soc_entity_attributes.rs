// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_model::{SocEntityFile, SocSourceValue, Transform};
use p4kx_testkit::{CryXmlByteOrder, CryXmlSignature, TestChunkFile, TestElement};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn soc(xml: Vec<u8>) -> Vec<u8> {
    const ENTITIES: u32 = 0x0004;
    TestChunkFile::crch().chunk(ENTITIES, 3, xml).bytes()
}

#[test]
fn parent_offsets_preserve_source_components_separately_from_the_local_transform() -> TestResult {
    let xml = br#"<Entities xmlns:x="urn:other">
        <Entity Radius="0" AttachmentType="FutureType" AttachmentTarget=" Slot A "
            x:AttachmentTarget="other" ParentOffsetPos="1, -2, 3e-2"
            ParentOffsetRot="2,3,4,5" ParentOffsetScale="0.75"/>
    </Entities>"#;
    let bytes = soc(xml.to_vec());
    let source = SocEntityFile::parse(&bytes)?;
    let chunk = source.entity_chunks().next().ok_or("entity chunk")??;
    let entity = chunk.entities().next().ok_or("attached entity")?;
    assert_eq!(
        entity.radius(),
        SocSourceValue::Present(0.0),
        "explicit zero"
    );
    assert_eq!(
        entity.attachment_type(),
        SocSourceValue::Present("FutureType"),
        "unknown labels remain visible"
    );
    assert_eq!(
        entity.attachment_target(),
        SocSourceValue::Present(" Slot A "),
        "unqualified target retains its spelling"
    );
    assert_eq!(
        entity.parent_offset_position(),
        SocSourceValue::Present([1.0, -2.0, 0.03]),
        "signed and fractional offsets"
    );
    assert_eq!(
        entity.parent_offset_rotation(),
        SocSourceValue::Present([2.0, 3.0, 4.0, 5.0]),
        "rotation keeps source order and magnitude"
    );
    assert_eq!(
        entity.parent_offset_scale(),
        SocSourceValue::Present(0.75),
        "parent scale is a scalar"
    );
    assert_eq!(
        entity.local_transform(),
        Some(Transform::IDENTITY),
        "parent fields leave the container-local defaults intact"
    );
    Ok(())
}

#[test]
fn absent_attributes_stay_independent_of_other_scopes_and_transform_defaults() -> TestResult {
    let xml = br#"<Entities xmlns:x="urn:other">
        <Entity x:Radius="1" attachmentType="other" Pos="1,2,3" Rotate="1,0,0,0" Scale="2,2,2">
            <Child AttachmentTarget="nested" ParentOffsetPos="4,5,6"/>
        </Entity>
    </Entities>"#;
    let bytes = soc(xml.to_vec());
    let source = SocEntityFile::parse(&bytes)?;
    let chunk = source.entity_chunks().next().ok_or("entity chunk")??;
    let entity = chunk.entities().next().ok_or("unattached entity")?;
    assert_eq!(entity.radius(), SocSourceValue::Absent, "qualified radius");
    assert_eq!(
        entity.attachment_type(),
        SocSourceValue::Absent,
        "exact case"
    );
    assert_eq!(
        entity.attachment_target(),
        SocSourceValue::Absent,
        "nested target"
    );
    assert_eq!(
        entity.parent_offset_position(),
        SocSourceValue::Absent,
        "direct position"
    );
    assert_eq!(
        entity.parent_offset_rotation(),
        SocSourceValue::Absent,
        "no inferred rotation"
    );
    assert_eq!(
        entity.parent_offset_scale(),
        SocSourceValue::Absent,
        "no inferred scale"
    );
    Ok(())
}

#[test]
fn invalid_values_do_not_hide_the_entity_or_change_its_transform() -> TestResult {
    let xml = br#"<Entities>
        <Entity Radius="inf" AttachmentType="   " AttachmentTarget="" Pos="7,8,9"
            ParentOffsetPos="1,NaN,3" ParentOffsetRot="0,1,2" ParentOffsetScale="1,1,1"/>
    </Entities>"#;
    let bytes = soc(xml.to_vec());
    let source = SocEntityFile::parse(&bytes)?;
    let chunk = source.entity_chunks().next().ok_or("entity chunk")??;
    let entity = chunk
        .entities()
        .next()
        .ok_or("entity with invalid fields")?;
    assert_eq!(entity.radius(), SocSourceValue::Invalid, "infinite radius");
    assert_eq!(
        entity.attachment_type(),
        SocSourceValue::Invalid,
        "blank type"
    );
    assert_eq!(
        entity.attachment_target(),
        SocSourceValue::Invalid,
        "empty target"
    );
    assert_eq!(
        entity.parent_offset_position(),
        SocSourceValue::Invalid,
        "nonfinite offset"
    );
    assert_eq!(
        entity.parent_offset_rotation(),
        SocSourceValue::Invalid,
        "short rotation"
    );
    assert_eq!(
        entity.parent_offset_scale(),
        SocSourceValue::Invalid,
        "unexpected triple"
    );
    assert_eq!(
        entity
            .local_transform()
            .ok_or("independent transform")?
            .translation(),
        [7.0, 8.0, 9.0],
        "the original position is still usable"
    );
    Ok(())
}

#[test]
fn repeated_binary_attributes_keep_their_coordinates_and_only_invalidate_their_field() -> TestResult
{
    let xml = TestElement::new("Entities")
        .child(
            TestElement::new("Entity")
                .attribute("Radius", "2")
                .attribute("AttachmentTarget", "a")
                .attribute("ParentOffsetScale", "2.5")
                .attribute("AttachmentTarget", "b")
                .attribute("Radius", "2"),
        )
        .to_cryxml(CryXmlSignature::CryXmlB, CryXmlByteOrder::Little);
    let bytes = soc(xml);
    let source = SocEntityFile::parse(&bytes)?;
    let chunk = source.entity_chunks().next().ok_or("entity chunk")??;
    let entity = chunk
        .entities()
        .next()
        .ok_or("entity with repeated fields")?;
    assert_eq!(
        entity.radius(),
        SocSourceValue::Invalid,
        "even identical repetitions"
    );
    assert_eq!(
        entity.attachment_target(),
        SocSourceValue::Invalid,
        "ambiguous target"
    );
    assert_eq!(
        entity.parent_offset_scale(),
        SocSourceValue::Present(2.5),
        "independent scalar"
    );
    let mut targets = entity
        .element()
        .attributes()
        .filter(|field| field.name() == "AttachmentTarget");
    let a = targets.next().ok_or("first raw target")?;
    let b = targets.next().ok_or("second raw target")?;
    assert_eq!([a.value(), b.value()], ["a", "b"], "raw target order");
    assert_ne!(a.position(), b.position(), "distinct source coordinates");
    Ok(())
}
