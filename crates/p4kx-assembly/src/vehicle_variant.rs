// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use crate::geometry::AppearanceOnlyVariant;
use crate::geometry_choice::GeometryChoice;
use crate::spec::EntitySpec;
use crate::{
    Attachment, EntityNode, Geometry, GeometryVariant, LoadoutResolver, MaterialVariant,
    MaterialVariantSelection, PaletteRef,
};

pub(super) enum VehicleVariant<'a> {
    Model(&'a GeometryVariant),
    Appearance(&'a AppearanceOnlyVariant),
    Material(MaterialVariantSelection<'a>),
}

impl<'a> VehicleVariant<'a> {
    pub(super) fn select(spec: &'a EntitySpec, selector: &str) -> Result<Self, &'static str> {
        const AMBIGUOUS: &str = "the appearance tag selects more than one source variant";
        let matches = |tags: &[String]| {
            !tags.is_empty() && tags.iter().all(|tag| tag.eq_ignore_ascii_case(selector))
        };
        let models = spec
            .variants
            .iter()
            .filter(|model| matches(model.tags()))
            .map(Self::Model);
        let appearances = spec
            .appearance_only
            .iter()
            .filter(|appearance| matches(&appearance.tags))
            .map(Self::Appearance);
        let material = MaterialVariant::select_unique(&spec.material_variants, &[selector])
            .map_err(|_| AMBIGUOUS)?
            .map(Self::Material);
        let mut choices = models.chain(appearances).chain(material);
        let selected = choices
            .next()
            .ok_or("the appearance tag selects no source variant")?;
        if choices.next().is_some() {
            return Err(AMBIGUOUS);
        }
        Ok(selected)
    }

    fn matching_palette(self, hull: &PaletteRef) -> Option<PaletteRef> {
        let matches = |palette: &PaletteRef| {
            palette.guid() == hull.guid() && palette.child_path() == hull.child_path()
        };
        match self {
            Self::Model(model) => model
                .geometry()
                .palette()
                .filter(|palette| matches(palette))
                .cloned(),
            Self::Appearance(appearance) => appearance
                .geometry
                .palette()
                .filter(|palette| matches(palette))
                .cloned(),
            Self::Material(material) => material.palette().filter(matches),
        }
    }
}

impl LoadoutResolver<'_> {
    pub(super) fn match_attachment_palettes(&mut self, root: &mut EntityNode, selector: &str) {
        let Some(hull) = root.geometry.as_ref().and_then(Geometry::palette) else {
            return;
        };
        for port in &mut root.ports {
            let Attachment::Entity(child) = &mut port.attachment else {
                continue;
            };
            if child.choice != GeometryChoice::Main {
                continue;
            }
            let Some(spec) = self.spec_of(child) else {
                continue;
            };
            let Ok(spec) = spec.as_ref() else {
                continue;
            };
            let Ok(variant) = VehicleVariant::select(spec, selector) else {
                continue;
            };
            // A colour variant can name a different model even for a handed pair of doors.
            if let Some(geometry) = &mut child.geometry
                && let Some(palette) = variant.matching_palette(hull)
            {
                geometry.palette = Some(palette);
            }
        }
    }
}
