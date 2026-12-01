// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_cryxml::{SourceAttributePosition, SourceDocument, SourceReadOptions};
use p4kx_model::{ChildContainerSource, ObjectContainer};
use p4kx_testkit::TestObjectContainer;

use super::TestResult;

#[test]
fn child_container_observation_captures_the_same_exact_original_declarations() -> TestResult {
    let descriptor = TestObjectContainer::new("ship")
        .raw_child(&[("Name", "decoy"), ("name", "cockpit"), ("pos", "1,2,3")])
        .raw_child(&[("name", "cockpit"), ("pos", "broken")])
        .raw_child(&[("name", "cockpit"), ("rot", "0,0,0,1")])
        .stream("ship.soc");
    for bytes in [descriptor.xml().into_bytes(), descriptor.cryxml()] {
        let placed = ObjectContainer::parse_with_child_sources(&bytes)?;
        assert_eq!(
            placed.container,
            ObjectContainer::parse(&bytes)?,
            "source capture must preserve value parsing and diagnostic placement states",
        );
        let [first, broken, last] = placed.container.children.as_slice() else {
            return Err("three physical Child declarations".into());
        };
        assert_eq!(first.name, "cockpit", "the capitalized decoy does not win");
        assert!(
            broken.malformed && last.transform().is_some(),
            "equal names keep their own placement states",
        );
        let sources = placed.child_sources.ok_or("original unrepaired document")?;
        check_original_positions(&bytes, &sources)?;
        let [first, second, third] = sources.as_slice() else {
            return Err("two valid placements and one refused independently".into());
        };
        assert_ne!(
            first.name, second.name,
            "equal names do not merge source positions"
        );
        assert_ne!(
            second.element, third.element,
            "the admitted third element stays distinct"
        );
        if let Some(SourceAttributePosition::Text(range)) = &first.name {
            assert_eq!(
                bytes.get(range.clone()),
                Some(br#"name="cockpit""#.as_slice()),
                "the text receipt addresses the original name spelling",
            );
        }
    }
    Ok(())
}

#[test]
fn repaired_container_text_retains_values_without_claiming_child_coordinates() -> TestResult {
    let mut bytes = b"<ObjectContainer><!--".to_vec();
    bytes.push(0xff);
    bytes.extend_from_slice(br#"--><ChildObjectContainers><Child name="cockpit"/></ChildObjectContainers></ObjectContainer>"#);
    let restored = ObjectContainer::parse_with_child_sources(&bytes)?;
    assert!(
        restored.child_sources.is_none(),
        "lossy recovery cannot establish original XML positions",
    );
    assert_eq!(
        restored.container,
        ObjectContainer::parse(&bytes)?,
        "requesting proof does not change successful repair behavior",
    );
    Ok(())
}

fn check_original_positions(bytes: &[u8], sources: &[ChildContainerSource]) -> TestResult {
    let document = SourceDocument::parse(bytes, SourceReadOptions::default())?;
    let section = document
        .root()
        .elements()
        .find(|child| child.name() == "ChildObjectContainers")
        .ok_or("physical child section")?;
    for (observed, original) in sources.iter().zip(section.elements()) {
        assert_eq!(
            observed.section,
            section.position(),
            "original membership section"
        );
        assert_eq!(
            observed.element,
            original.position(),
            "physical Child occurrence"
        );
        let attribute = |name| {
            original
                .attributes()
                .find(|attribute| attribute.name() == name)
                .map(|attribute| attribute.position().clone())
        };
        assert_eq!(
            observed.name,
            attribute("name"),
            "the actual selected name attribute"
        );
        assert_eq!(
            observed.position,
            attribute("pos"),
            "the actual placement operand"
        );
        assert_eq!(
            observed.rotation,
            attribute("rot"),
            "the actual rotation operand"
        );
    }
    Ok(())
}
