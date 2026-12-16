// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::time::UNIX_EPOCH;

use p4kx_export::CatalogOptions;
use p4kx_export::catalog_queries::{
    CatalogLanguageSelection, CatalogQuerySession, CatalogRecordSelection, DefinitionStatus,
};
use p4kx_extraction::{Archive, DataForgeEntry, Filter, Language, SourceValueState};
use p4kx_testkit::{
    ArchiveBuilder, DataForgeBuilder, TestEntity, TestEntry, TestInstance, TestRecord, TestStruct,
    TestType, TestValue,
};

use super::component_parity;
use super::{Route, TestResult};
use crate::sdk_fixture_catalogs::FixtureCatalogs;

const DASHBOARDS: &str = "/configurations/seatDashboards";
const LISTS: &str = "/configurations/displayViewLists";
const VIEWS: &str = "/configurations/displayViews";
const OWNER: &str = "libs/foundry/records/entities/fixtures/pilot_dashboard";
const COMPONENT: &str = "SCItemSeatDashboardParams";
const PARAMS: &str = "SCItemSeatDashboardMFDParams";
const LIST: &str = "SMFDViewList";
const GROUP: &str = "SMasterModeMFDViewList";
const VIEW: &str = "SMFDView";
const OVERRIDE: &str = "SManufacturerMFDView";
const CANVAS: &str = "BuildingBlocks_Canvas";
const STYLE: &str = "BuildingBlocks_Style";
const LIST_ID: u128 = 2;
const VIEW_ID: u128 = 3;
const MISSING_ID: u128 = 55;
const VIEW_INDEX: u32 = 2;
const EMPTY_SLOTS: [usize; 5] = [4, 5, 5, 5, 5];

pub(super) fn read() -> TestResult<[Route; 3]> {
    let (_folder, archive) = fixture(TestValue::Reference(LIST_ID))?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    let all = CatalogRecordSelection::All;
    Ok([
        session.with_seat_dashboards(all, None, |snapshot| {
            Route::queried_rows(DASHBOARDS, snapshot.rows(), None)
        })??,
        session.with_display_view_lists(all, None, |snapshot| {
            Route::queried_rows(LISTS, snapshot.rows(), None)
        })??,
        session.with_display_views(all, None, |snapshot| {
            Route::queried_rows(VIEWS, snapshot.rows(), None)
        })??,
    ])
}

#[test]
fn filtered_dashboard_follows_only_referenced_lists_and_views() -> TestResult {
    let (_folder, archive) = fixture(TestValue::Reference(LIST_ID))?;
    let catalog = filtered_catalog(&archive)?;
    let session = CatalogQuerySession::open(
        &archive,
        CatalogLanguageSelection::Selected(&[Language::English]),
        None,
    )?;
    session.with_seat_dashboards(
        CatalogRecordSelection::RecordIndex(0),
        None,
        |snapshot| -> TestResult {
            component_parity::marker_parity(DASHBOARDS, &snapshot, &catalog)?;
            let [dashboard] = snapshot.rows() else {
                return Err("expected one dashboard".into());
            };
            assert_eq!(
                dashboard.owner.component_ordinal().value(),
                Some(&1),
                "the physical component slot includes the unrelated component"
            );
            let params = dashboard.mfd_params.value().ok_or("display parameters")?;
            assert_eq!(
                params
                    .available_views
                    .value()
                    .ok_or("view list")?
                    .resolved_index(),
                Some(1),
                "the dashboard points to the second physical Record"
            );
            Ok(())
        },
    )??;
    check_groups(&session, &catalog)?;
    check_view(&session, &catalog)
}

fn check_groups(session: &CatalogQuerySession<'_>, catalog: &FixtureCatalogs) -> TestResult {
    session.with_display_view_lists(
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            component_parity::marker_parity(LISTS, &snapshot, catalog)?;
            let [list] = snapshot.rows() else {
                return Err("expected one display list".into());
            };
            let groups = list.views.value().ok_or("master modes")?;
            assert_eq!(
                groups.len(),
                EMPTY_SLOTS.len(),
                "all five master modes survive"
            );
            let mut nulls = 0;
            for (group, empty) in groups.iter().zip(EMPTY_SLOTS) {
                let group = group.value().ok_or("view group")?;
                let slots = group.master_mode_views.value().ok_or("display positions")?;
                assert_eq!(slots.len(), 12, "one slot per physical position");
                for (position, slot) in slots.iter().enumerate() {
                    if position % 2 == 1 && position / 2 < empty {
                        assert_eq!(
                            slot.state(),
                            SourceValueState::Null,
                            "empty position {position}"
                        );
                        nulls += 1;
                    } else {
                        assert_eq!(
                            slot.value().ok_or("view reference")?.resolved_index(),
                            Some(VIEW_INDEX),
                            "duplicate links survive at position {position}"
                        );
                    }
                }
            }
            assert_eq!(nulls, 24, "null references retain their own slots");
            Ok(())
        },
    )?
}

fn check_view(session: &CatalogQuerySession<'_>, catalog: &FixtureCatalogs) -> TestResult {
    let selected = CatalogRecordSelection::RecordIndex(VIEW_INDEX);
    session.with_display_views(selected, None, |snapshot| -> TestResult {
        component_parity::marker_parity(VIEWS, &snapshot, catalog)?;
        let [view] = snapshot.rows() else {
            return Err("expected the linked view exactly once".into());
        };
        let key = view.name.value().ok_or("display label")?;
        let label = snapshot.game_text(key).ok_or("protected text")?;
        assert_eq!(
            label.key().value(),
            Some(&"@fixture_screen"),
            "original key"
        );
        let texts = label.translations().value().ok_or("languages")?;
        assert!(
            texts
                .values()
                .any(|text| text.display_text.value().is_some_and(|s| s == "Screen")),
            "the requested language resolves the display name"
        );
        assert_eq!(view.view_type.value(), Some(&"Home"), "view category");
        assert_eq!(
            view.url_postfix.value(),
            Some(&""),
            "explicit empty URL suffix"
        );
        assert_eq!(
            view.casts_use_portrait.value(),
            Some(&true),
            "portrait selection"
        );
        assert_eq!(
            view.portrait_canvas.state(),
            SourceValueState::Null,
            "null portrait"
        );
        let styles = view
            .landscape_canvas_style_override
            .value()
            .ok_or("styles")?;
        let [entry] = styles.as_slice() else {
            return Err("expected one style override".into());
        };
        let style = entry.value().ok_or("style override")?;
        assert_eq!(
            style.canvas.value().ok_or("style canvas")?.resolved_index(),
            Some(4),
            "the override retains its canvas"
        );
        Ok(())
    })?
}

#[test]
fn missing_view_list_preserves_dashboard_guid_without_admitting_another_list() -> TestResult {
    let (_folder, archive) = fixture(TestValue::Reference(MISSING_ID))?;
    let catalog = filtered_catalog(&archive)?;
    let session =
        CatalogQuerySession::open(&archive, CatalogLanguageSelection::Selected(&[]), None)?;
    session.with_seat_dashboards(
        CatalogRecordSelection::All,
        None,
        |snapshot| -> TestResult {
            component_parity::marker_parity(DASHBOARDS, &snapshot, &catalog)?;
            let [dashboard] = snapshot.rows() else {
                return Err("expected one dashboard".into());
            };
            let params = dashboard.mfd_params.value().ok_or("display parameters")?;
            let missing = params.available_views.value().ok_or("dangling link")?;
            assert!(
                matches!(missing.status(), DefinitionStatus::Dangling),
                "missing list"
            );
            let guid = missing.guid();
            let id = guid.value().ok_or("missing list GUID")?;
            assert_eq!(
                id.to_string().replace('-', ""),
                format!("{MISSING_ID:032x}"),
                "the unresolved list keeps its original GUID"
            );
            assert_eq!(
                missing.resolved_index(),
                None,
                "no substitute Record is chosen"
            );
            Ok(())
        },
    )??;
    for table in [LISTS, VIEWS] {
        assert_eq!(
            catalog
                .markers
                .pointer(&format!("{table}/rows"))
                .ok_or("display rows")?,
            &serde_json::json!([]),
            "a dangling link cannot admit unrelated definitions in {table}"
        );
    }
    Ok(())
}

fn filtered_catalog(archive: &Archive) -> TestResult<FixtureCatalogs> {
    let filter = Filter::new(OWNER);
    let mut options = CatalogOptions::new(UNIX_EPOCH);
    options.filter = Some(&filter);
    FixtureCatalogs::build(archive, &DataForgeEntry::read(archive)?, options)
}

fn fixture(link: TestValue) -> TestResult<(tempfile::TempDir, Archive)> {
    let dashboard = TestInstance::new(COMPONENT).value(
        "MFDParams",
        TestValue::Struct(TestInstance::new(PARAMS).value("availableViews", link)),
    );
    let data = display_schema()
        .record(
            TestEntity::new(1, "PilotDashboard", OWNER)
                .component(TestValue::Struct(TestInstance::new("OtherComponent")))
                .component(TestValue::Struct(dashboard))
                .record(),
        )
        .record(
            TestRecord::new(
                LIST_ID,
                LIST,
                "SMFDViewList.Default",
                "libs/foundry/records/lists/default",
            )
            .value("views", TestValue::Array(EMPTY_SLOTS.map(group).into())),
        )
        .record(display_view(VIEW_ID, "home"))
        .record(display_view(4, "unrelated"))
        .record(TestRecord::new(
            5,
            CANVAS,
            "Canvas",
            "libs/foundry/records/canvas",
        ))
        .record(TestRecord::new(
            6,
            STYLE,
            "Style",
            "libs/foundry/records/style",
        ))
        .build();
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Data.p4k");
    ArchiveBuilder::new()
        .entry(TestEntry::stored("Data/Game2.dcb", data))
        .entry(TestEntry::stored(
            Language::English.global_ini_path(),
            b"fixture_screen=Screen\n",
        ))
        .write_to(&path)?;
    Ok((folder, Archive::open(path)?))
}

fn display_schema() -> DataForgeBuilder {
    p4kx_testkit::entity_schema(DataForgeBuilder::new().version(8))
        .enumeration("DisplayType", ["Home"])
        .structure(TestStruct::new("OtherComponent").parent("DataForgeComponentParams"))
        .structure(
            TestStruct::new(COMPONENT)
                .parent("DataForgeComponentParams")
                .field("MFDParams", TestType::Class(PARAMS.to_owned())),
        )
        .structure(
            TestStruct::new(PARAMS).field("availableViews", TestType::ReferenceTo(LIST.to_owned())),
        )
        .structure(TestStruct::new(LIST).array("views", TestType::Class(GROUP.to_owned())))
        .structure(
            TestStruct::new(GROUP).array("MasterModeViews", TestType::ReferenceTo(VIEW.to_owned())),
        )
        .structure(TestStruct::new(CANVAS))
        .structure(TestStruct::new(STYLE))
        .structure(
            TestStruct::new(OVERRIDE)
                .field("manufacturerStyle", TestType::ReferenceTo(STYLE.to_owned()))
                .field("canvas", TestType::ReferenceTo(CANVAS.to_owned())),
        )
        .structure(
            TestStruct::new(VIEW)
                .field("name", TestType::Locale)
                .field("viewType", TestType::Enum("DisplayType".to_owned()))
                .field("urlpostfix", TestType::String)
                .field("castsUsePortrait", TestType::Bool)
                .field("portraitCanvas", TestType::ReferenceTo(CANVAS.to_owned()))
                .array(
                    "landscapeCanvasStyleOverride",
                    TestType::Class(OVERRIDE.to_owned()),
                ),
        )
}

fn group(empty: usize) -> TestValue {
    let mut slots = vec![TestValue::Reference(VIEW_ID); 12];
    for slot in slots.iter_mut().skip(1).step_by(2).take(empty) {
        *slot = TestValue::Null;
    }
    TestValue::Struct(TestInstance::new(GROUP).value("MasterModeViews", TestValue::Array(slots)))
}

fn display_view(id: u128, name: &str) -> TestRecord {
    let style = TestInstance::new(OVERRIDE)
        .value("manufacturerStyle", TestValue::Reference(6))
        .value("canvas", TestValue::Reference(5));
    TestRecord::new(
        id,
        VIEW,
        format!("{VIEW}.{name}"),
        format!("libs/foundry/records/screens/{name}"),
    )
    .value("name", TestValue::text("@fixture_screen"))
    .value("viewType", TestValue::text("Home"))
    .value("urlpostfix", TestValue::text(""))
    .value("castsUsePortrait", TestValue::Bool(true))
    .value("portraitCanvas", TestValue::Null)
    .value(
        "landscapeCanvasStyleOverride",
        TestValue::Array(vec![TestValue::Struct(style)]),
    )
}
