// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::borrow::Cow;

use p4kx_extraction::{CancelToken, EvidenceMode, EvidenceStatus};

use super::owner_visit::{self, EntityScope, OwnerInputs};
use super::part_index_visit::PartIndex;
use super::read::Query;
use super::rows::Family;
use super::{ItemDefinitionSelection, snapshot};
use crate::CatalogError;
use crate::build::catalog_queries::unlocalized_record_query::plan::Owner;
use crate::catalog_projection;
use crate::catalog_queries::part_index::{
    PartIndexEntry, PartNameValue, PartTextValue, PartValue, PartValueSummary,
};
use crate::catalog_queries::{CanonicalText, PublicNameRef, ValueSelection, ValuesOnly};
use crate::catalog_query_session;
use crate::catalog_v3::catalog_item_components::item_definition::part_fields::PartFields;
use crate::record_fields;
use crate::texts::CATALOG_LANGUAGES;

impl ValuesOnly<'_, '_> {
    /// Visits selected parts without assessing origins or field completeness.
    /// Ambiguous declarations retain the full decoder's selection rules.
    ///
    /// # Errors
    /// Returns input, cancellation or visitor errors.
    pub fn visit_part_index<E: From<CatalogError>>(
        &self,
        selection: ItemDefinitionSelection<'_>,
        cancel: Option<&CancelToken>,
        mut visit: impl FnMut(u32, &PartValue<'_>) -> Result<(), E>,
    ) -> Result<PartValueSummary, E> {
        let (records, indices) = selection.parts();
        self.parsed
            .project_fallible(cancel, |archive, entry, forge| {
                let query = Query {
                    archive,
                    entry,
                    forge,
                    selection: records,
                    languages: self.parsed.languages(),
                    cancel,
                };
                let mut missing_record_indices = Vec::new();
                let mut owner_count = 0_usize;
                let (declared, selection) = query.visit_localized::<E>(
                    Family::Definitions,
                    EntityScope::Items(indices),
                    &mut missing_record_indices,
                    |owner, inputs, _| {
                        let index = owner.record.index();
                        owner_count = owner_count
                            .checked_add(1)
                            .ok_or_else(owner_visit::counter_overflow)?;
                        read(&query, owner, inputs, |part| {
                            catalog_query_session::checkpoint(cancel)?;
                            visit(index, part)
                        })
                    },
                )?;
                Ok(PartValueSummary {
                    availability: owner_visit::observed_availability(declared, owner_count),
                    owner_count,
                    selection: ValueSelection::physical(selection),
                    missing_record_indices,
                    evidence: EvidenceStatus::Unassessed,
                })
            })
    }
}

fn read<E: From<CatalogError>>(
    query: &Query<'_>,
    owner: Owner<'_>,
    inputs: &OwnerInputs<'_, '_>,
    visit: impl FnOnce(&PartValue<'_>) -> Result<(), E>,
) -> Result<(), E> {
    catalog_query_session::checkpoint(query.cancel)?;
    let Some(fields) = PartFields::read(query.forge, &owner.tree) else {
        return query.visit_equipment_owner::<PartIndex, E>(
            EvidenceMode::ValuesOnly,
            owner,
            inputs,
            |rows| {
                let part = PartIndexEntry::read(&rows.rows, |id| {
                    snapshot::find_public_name(&rows.public_names, id)
                })?;
                let name = part.name.and_then(borrow_name);
                visit(&PartValue {
                    guid: part.guid,
                    class_name: part.class_name,
                    name: name.as_ref(),
                    item_type: part.item_type,
                    item_subtype: part.item_subtype,
                    size: part.size,
                    grade: part.grade,
                    tags: part.tags,
                    required_tags: part.required_tags,
                    evidence: Some(EvidenceStatus::Unassessed),
                })
            },
        );
    };
    let class_name = record_fields::class_name(&owner.tree);
    let guid = owner.tree.guid();
    drop(owner);
    let name = fields.name.map(|key| public_name(key, inputs));
    visit(&PartValue {
        guid,
        class_name: (!class_name.is_empty()).then_some(class_name),
        name: name.as_ref(),
        item_type: fields.item_type,
        item_subtype: fields.item_subtype,
        size: fields.size.as_ref(),
        grade: fields.grade.as_ref(),
        tags: fields.tags,
        required_tags: fields.required_tags,
        evidence: Some(EvidenceStatus::Unassessed),
    })
}

fn public_name<'read>(key: &'read str, inputs: &'read OwnerInputs<'_, '_>) -> PartNameValue<'read> {
    let translations = CATALOG_LANGUAGES
        .into_iter()
        .filter(|&language| inputs.sources.entry(language).is_some())
        .map(|language| {
            let forms = inputs
                .texts
                .lookup_forms(language, key)
                .map(|forms| PartTextValue {
                    source_text: forms.source,
                    display_text: forms.display,
                });
            (language.code(), forms)
        })
        .collect();
    PartNameValue {
        id: Cow::Owned(catalog_projection::public_name_identifier(key)),
        key,
        translations,
    }
}

fn borrow_name<'read>(
    name: &'read CanonicalText<'_, PublicNameRef>,
) -> Option<PartNameValue<'read>> {
    let translations = name
        .translations()
        .value()?
        .iter()
        .map(|(code, forms)| {
            let text = forms
                .source_text
                .value()
                .zip(forms.display_text.value())
                .map(|(source, display)| PartTextValue {
                    source_text: source.as_ref(),
                    display_text: Cow::Borrowed(display.as_ref()),
                });
            (code.as_str(), text)
        })
        .collect();
    Some(PartNameValue {
        id: Cow::Borrowed(name.id().value()?),
        key: name.key().value()?,
        translations,
    })
}
