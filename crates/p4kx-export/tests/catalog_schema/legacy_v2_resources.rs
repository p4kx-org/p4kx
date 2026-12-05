// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Check resource fields across physical definitions, ordered components and derived joins.

use std::collections::BTreeSet;

use serde_json::Value;

use super::Result;
use super::text_routes::{self, TextDomain, TextPresence};
use crate::legacy_v2_inventory::{self, Inventory};
use crate::schema_navigation;

const GROUP: &str = "/definitions/resourceGroups/rows/[]";
const QUANTIZATION: &str = "/definitions/qualityQuantizations/rows/[]";
const DISTRIBUTION: &str = "/definitions/qualityDistributions/rows/[]";
const ENTITY: &str = "/definitions/mineableEntities/rows/[]";
const COMPOSITION: &str = "/mineableCompositions/[]";
const ELEMENT: &str = "/mineableElements/[]";

struct Routes<'schema, 'inventory> {
    schema: &'schema Value,
    remaining: BTreeSet<&'inventory str>,
}

#[test]
fn released_resource_fields_have_typed_destinations() -> Result {
    let inventory = Inventory::collect(&legacy_v2_inventory::released_schema()?)?;
    let schema = p4kx_export::catalog_schema();
    for (family, path) in [
        ("resourceGroups", GROUP),
        ("qualityQuantizations", QUANTIZATION),
        ("qualityDistributions", DISTRIBUTION),
        ("mineableEntities", ENTITY),
        ("mineableCompositions", COMPOSITION),
        ("mineableElements", ELEMENT),
    ] {
        let row = schema_navigation::schema_at(&schema, path)?;
        let mut routes = Routes {
            schema: &schema,
            remaining: super::family_fields(&inventory, family)?,
        };
        for field in super::HEADER {
            routes.claim(field)?;
            text_routes::check_string(&schema, &format!("{path}{field}/value"))?;
        }
        match path {
            GROUP => routes.group(row)?,
            QUANTIZATION => routes.quantization(row)?,
            DISTRIBUTION => routes.distribution(row)?,
            ENTITY => routes.entity(row)?,
            COMPOSITION => routes.composition(row)?,
            ELEMENT => routes.element(row)?,
            _ => return Err(format!("unmapped resource family {family}").into()),
        }
        assert!(
            routes.remaining.is_empty(),
            "unmapped {family} fields: {:?}",
            routes.remaining
        );
    }
    Ok(())
}

impl<'schema> Routes<'schema, '_> {
    fn claim(&mut self, field: &str) -> Result {
        if !self.remaining.remove(field) {
            return Err(format!("unknown or duplicate released field {field}").into());
        }
        Ok(())
    }

    fn at(&self, node: &'schema Value, path: &str) -> Result<&'schema Value> {
        schema_navigation::schema_from(self.schema, node, path)
    }

    fn typed(&mut self, old: &str, node: &'schema Value, path: &str, definition: &str) -> Result {
        self.claim(old)?;
        let target = self.at(node, path)?;
        let expected = self
            .schema
            .pointer(&format!("/$defs/{definition}"))
            .ok_or_else(|| format!("missing {definition}"))?;
        assert_eq!(target, expected, "typed destination for {old} at {path}");
        Ok(())
    }

    fn reference(&mut self, old: &str, node: &'schema Value, path: &str) -> Result {
        self.typed(old, node, &format!("{path}/value/guid/value"), "Guid")
    }

    fn numbers(&mut self, old: &str, node: &'schema Value, fields: &[&str]) -> Result {
        for field in fields {
            self.typed(
                &format!("{old}/{field}"),
                node,
                &format!("{field}/value"),
                "ResourceNumber",
            )?;
        }
        Ok(())
    }

    fn text(&mut self, row: &str, name: &str, domain: TextDomain) -> Result {
        for suffix in ["", "/key", "/en", "/de"] {
            self.claim(&format!("/{name}{suffix}"))?;
        }
        text_routes::check_text_route(self.schema, row, name, domain, TextPresence::Direct)
    }

    fn projection(&self, owner: &'schema Value, name: &str) -> Result<&'schema Value> {
        let projection =
            schema_navigation::schema_at(self.schema, &format!("/projections/{name}/rows/[]"))?;
        for key in ["guid/value", "recordIndex/value"] {
            assert_eq!(
                self.at(owner, key)?,
                self.at(projection, key)?,
                "join key {name}/{key}"
            );
        }
        Ok(projection)
    }

    fn group(&mut self, row: &'schema Value) -> Result {
        self.text(GROUP, "name", TextDomain::PublicName)?;
        let parents = self.projection(row, "resourceGroupParents")?;
        self.reference("/parentGuid", parents, "parent")
    }

    fn composition(&mut self, row: &'schema Value) -> Result {
        self.text(COMPOSITION, "depositName", TextDomain::GameText)?;
        self.numbers("", row, &["minimumDistinctElements"])?;
        self.claim("/parts")?;
        let part = self.at(row, "parts/value/[]/value")?;
        self.reference("/parts/[]/mineableElementGuid", part, "mineableElement")?;
        self.numbers(
            "/parts/[]",
            part,
            &[
                "curveExponent",
                "maxPercentage",
                "minPercentage",
                "probability",
                "qualityScale",
            ],
        )
    }

    fn element(&mut self, row: &'schema Value) -> Result {
        self.reference("/resourceTypeGuid", row, "resourceType")?;
        for field in [
            "clusterFactor",
            "explosionMultiplier",
            "instability",
            "optimalWindowMidpoint",
            "optimalWindowMidpointRandomness",
            "optimalWindowThinness",
            "resistance",
        ] {
            self.typed(
                &format!("/{field}"),
                row,
                &format!("{field}/value"),
                "ResourceFloat32",
            )?;
        }
        Ok(())
    }

    fn entity(&mut self, row: &'schema Value) -> Result {
        let mining = self.at(row, "mining/[]")?;
        let radar = self.at(row, "radar/[]")?;
        for component in [mining, radar] {
            self.at(component, "sourcePosition/value")?;
        }
        self.reference("/mineableCompositionGuid", mining, "composition")?;
        self.reference("/miningGlobalParamsGuid", mining, "globalParams")?;
        let properties = self.at(radar, "properties/value")?;
        self.reference("/radarContactTypeGuid", properties, "contactType")?;
        let base = self.at(properties, "baseSignatureParams/value")?;
        self.typed(
            "/signatures",
            base,
            "signatures/value/[]/value",
            "ResourceFloat32",
        )?;
        self.claim("/scanSignature")?;
        let scan = self.at(base, "scanSignature/value")?;
        assert_eq!(
            scan.get("format").and_then(Value::as_str),
            Some("float"),
            "derived scan value"
        );
        Ok(())
    }

    fn variant(&self, source: &'schema Value, tag: &str) -> Result<&'schema Value> {
        let variants = self
            .at(source, "payload/value")?
            .get("oneOf")
            .and_then(Value::as_array)
            .ok_or("quality payload variants")?;
        let mut matches = variants.iter().filter(|branch| {
            branch
                .pointer("/properties/type/const")
                .and_then(Value::as_str)
                == Some(tag)
        });
        let branch = matches
            .next()
            .ok_or_else(|| format!("missing payload variant {tag}"))?;
        assert!(matches.next().is_none(), "unique payload variant {tag}");
        schema_navigation::resolve(self.schema, branch)
    }

    fn inline(&self, source: &'schema Value) -> Result<&'schema Value> {
        let reference = self.variant(source, "recordRef")?;
        self.at(reference, "reference/value/guid/value")?;
        self.variant(source, "emptyBase")?;
        self.at(self.variant(source, "inline")?, "value/value")
    }

    fn curve(&mut self, old: &str, node: &'schema Value) -> Result {
        self.claim(old)?;
        self.claim(&format!("{old}/kind"))?;
        let kind = self.at(node, "sourceType/value")?;
        assert_eq!(
            kind.get("type").and_then(Value::as_str),
            Some("string"),
            "concrete distribution kind"
        );
        let curve = self.inline(node)?;
        self.numbers(old, curve, &["min", "max", "mean", "stddev"])
    }

    fn distribution(&mut self, row: &'schema Value) -> Result {
        let default = self.at(row, "qualityDistribution/value")?;
        self.curve("/distribution", default)?;
        self.claim("/overrides")?;
        let overrides = self.inline(self.at(row, "locationOverride/value")?)?;
        let slot = self.at(overrides, "locationOverrideList/value/[]/value")?;
        self.variant(slot, "emptyBase")?;
        let entry = self.variant(slot, "entry")?;
        self.reference("/overrides/[]/locationGuid", entry, "location")?;
        let curve = self.at(entry, "qualityDistribution/value")?;
        self.curve("/overrides/[]/distribution", curve)
    }

    fn quantization(&mut self, row: &'schema Value) -> Result {
        self.claim("/bands")?;
        let quantization = self.inline(self.at(row, "qualityQuantization/value")?)?;
        let band = self.at(quantization, "bands/value/[]/value")?;
        self.numbers("/bands/[]", band, &["start", "end", "mappedValue"])?;
        let resources = self.projection(row, "qualityQuantizationResources")?;
        self.at(resources, "eligibility/value")?;
        self.typed(
            "/resourceTypeGuids",
            resources,
            "resourceTypeGuids/value/[]/value",
            "Guid",
        )
    }
}
