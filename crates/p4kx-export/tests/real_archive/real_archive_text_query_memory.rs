// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::env;

use p4kx_export::catalog_queries::law::LawFamily;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, ParsedCatalogQueries, ReputationSelection,
};

use super::{ALL, TestResult, Texts, require_owners};
use crate::real_archive_scoped_equipment_sdk::equipment_input;
use crate::real_archive_verification::print_line;

type Reader = fn(&ParsedCatalogQueries<'_>, &mut Texts) -> TestResult;

#[test]
#[ignore = "installed Archive: run one contributor with all available languages in a fresh process"]
fn installed_text_contributor_cold_query() -> TestResult {
    let name = env::var("P4KX_TEXT_CONTRIBUTOR")?;
    let read = reader(&name)?;
    equipment_input::with_archive(|archive| {
        let session =
            CatalogQuerySession::open(archive, CatalogLanguageSelection::AllAvailable, None)?;
        let mut texts = Texts::new();
        read(&session.parsed(None)?, &mut texts)?;
        print_line(&format!(
            "textContributorMeasured={name} public={} game={}",
            texts.public.by_key.len(),
            texts.game.by_key.len(),
        ));
        Ok(())
    })
}

fn reader(name: &str) -> TestResult<Reader> {
    match name {
        "law" => Ok(law),
        "joint_reputation" => Ok(joint_reputation),
        "location_declarations" => Ok(location_declarations),
        "contract_scopes" => Ok(contract_scopes),
        "ship_sources" => Ok(ship_sources),
        "equipment_texts" => Ok(equipment_texts),
        "item_ports" => Ok(item_ports),
        "declared_equipment" => Ok(declared_equipment),
        "interactions" => Ok(interactions),
        "blueprints" => Ok(blueprints),
        "resource_groups" => Ok(resource_groups),
        _ => Err("select one registered text contributor".into()),
    }
}

pub(super) fn law(parsed: &ParsedCatalogQueries<'_>, texts: &mut Texts) -> TestResult {
    parsed.with_law(LawFamily::All, ALL, None, |s| {
        texts.add(&s.public_names, &s.game_texts)
    })?
}

pub(super) fn joint_reputation(parsed: &ParsedCatalogQueries<'_>, texts: &mut Texts) -> TestResult {
    parsed.with_reputation(ReputationSelection::all(), None, |s| {
        texts.add(&s.public_names, &s.game_texts)
    })?
}

pub(super) fn location_declarations(
    parsed: &ParsedCatalogQueries<'_>,
    texts: &mut Texts,
) -> TestResult {
    parsed.with_location_entity_declarations(ALL, None, None, |s| texts.game.add(&s.game_texts))?
}

pub(super) fn contract_scopes(parsed: &ParsedCatalogQueries<'_>, texts: &mut Texts) -> TestResult {
    parsed.with_contract_scopes(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))?
}

pub(super) fn ship_sources(parsed: &ParsedCatalogQueries<'_>, texts: &mut Texts) -> TestResult {
    parsed.with_ship_sources(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))?
}

pub(super) fn equipment_texts(parsed: &ParsedCatalogQueries<'_>, texts: &mut Texts) -> TestResult {
    parsed.with_ammo_definitions(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))?
}

pub(super) fn item_ports(parsed: &ParsedCatalogQueries<'_>, texts: &mut Texts) -> TestResult {
    require_owners(&parsed.visit_item_ports(ALL, None, |_, s| texts.public.add(&s.public_names))?)
}

pub(super) fn declared_equipment(
    parsed: &ParsedCatalogQueries<'_>,
    texts: &mut Texts,
) -> TestResult {
    require_owners(
        &parsed
            .visit_declared_equipment(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))?,
    )
}

pub(super) fn interactions(parsed: &ParsedCatalogQueries<'_>, texts: &mut Texts) -> TestResult {
    require_owners(&parsed.visit_interactions(ALL, None, |_, s| {
        texts.add(s.public_names(), s.game_texts())
    })?)
}

pub(super) fn blueprints(parsed: &ParsedCatalogQueries<'_>, texts: &mut Texts) -> TestResult {
    parsed.with_blueprints(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))?
}

pub(super) fn resource_groups(parsed: &ParsedCatalogQueries<'_>, texts: &mut Texts) -> TestResult {
    parsed.with_resource_groups(ALL, None, |s| texts.add(s.public_names(), s.game_texts()))?
}

#[test]
fn unknown_contributor_cannot_expand_the_measured_scope() {
    assert!(reader("all").is_err());
    assert!(reader("").is_err());
}
