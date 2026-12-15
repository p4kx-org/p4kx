// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::cell::RefCell;

use p4kx_extraction::{CancelToken, RecordTree, SourcedValue};

use super::{AttachmentDefinition, ItemPurchasable, Observed, item_attachment, localization_read};
use crate::CatalogError;
use crate::catalog_projection::CatalogProjection;
use crate::catalog_read::original::OriginalFlowFields;
use crate::catalog_read::scoped_source_read::ScopedSourceRead;
use crate::catalog_text_contract::PublicNameRef;
use crate::catalog_v3::catalog_item_components::selection::ItemSourceSelection;
use crate::record_observation::RecordObservation;
use crate::resource_number::ResourceNumber;
use crate::source_fields::FieldError;
use crate::source_header::RecordNaming;
use crate::template_field_capture::TemplateFieldCapture;

pub(crate) struct PartFit<'source> {
    pub(crate) item_type: SourcedValue<&'source str>,
    pub(crate) item_subtype: SourcedValue<&'source str>,
    pub(crate) size: SourcedValue<ResourceNumber>,
    pub(crate) tags: SourcedValue<&'source str>,
    pub(crate) required_tags: SourcedValue<&'source str>,
    pub(crate) grade: SourcedValue<ResourceNumber>,
}

impl<'source> PartFit<'source> {
    pub(super) fn read(
        definition: &AttachmentDefinition<'_, '_, '_, 'source>,
        notes: &mut Vec<FieldError>,
    ) -> Result<Self, CatalogError> {
        let item_type = definition.item_type(notes)?;
        let tags = definition.tags(notes)?;
        let source = definition.observed();
        Ok(Self {
            item_type,
            item_subtype: source.borrowed_label("SubType", notes)?,
            size: source.authored_number("Size", notes)?,
            tags,
            required_tags: definition.required_tags(notes)?,
            grade: source.authored_number("Grade", notes)?,
        })
    }
}

pub(crate) struct PartIndexRow<'source> {
    pub(crate) identity: RecordNaming<'source>,
    pub(crate) fit: Option<PartFit<'source>>,
    pub(crate) name: Option<PublicNameRef>,
}

impl<'source> PartIndexRow<'source> {
    pub(crate) fn read(
        tree: &RecordTree<'source>,
        projection: &CatalogProjection<'_, 'source>,
        admission: &RecordObservation<'_, 'source>,
        cancel: Option<&CancelToken>,
    ) -> Result<ScopedSourceRead<Self>, CatalogError> {
        let input = projection.original();
        let scope = input.record_scope(admission.record(), tree)?;
        let originals = OriginalFlowFields::read(&scope, cancel)?;
        let capture = TemplateFieldCapture::new(&originals, input, admission)?;
        let numbers = RefCell::new(Vec::new());
        let mut notes = Vec::new();
        let mut row = Self {
            identity: RecordNaming::read(tree, projection.origins())?,
            fit: None,
            name: None,
        };
        let selection = ItemSourceSelection::read_attachment(tree, &originals)?;
        let mut complete = selection.origin().source_set_complete();
        if let Some((value, _)) = item_attachment::first(tree) {
            let component = Observed::new(
                &originals,
                input,
                originals.fact(value)?,
                &capture,
                &numbers,
            );
            let attachment =
                AttachmentDefinition::read(component, &mut notes, |definition, notes| {
                    let fit = PartFit::read(definition, notes)?;
                    let name = localization_read::with_name(
                        definition.observed(),
                        projection,
                        notes,
                        |_, _, name, _| Ok(name.into_value()),
                    )?;
                    Ok((fit, name.into_value().flatten()))
                })?;
            if let Some((fit, name)) = attachment.into_value() {
                row.fit = Some(fit);
                row.name = name;
            }
        } else {
            row.name =
                ItemSourceSelection::with_purchasable(tree, &originals, |ordinal, value| {
                    complete &= ordinal.origin().source_set_complete();
                    let Some(value) = value else {
                        return Ok(None);
                    };
                    let source = Observed::new(
                        &originals,
                        input,
                        originals.fact(value)?,
                        &capture,
                        &numbers,
                    );
                    let (name, _) =
                        ItemPurchasable::read_display_name(source, &mut notes, |fact| {
                            projection.public_name_fact(fact)
                        })?;
                    Ok(name.into_value())
                })?;
        }
        Ok(ScopedSourceRead::new(row, notes, complete))
    }
}
