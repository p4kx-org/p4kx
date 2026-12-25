// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::path::Path;

use p4kx_testkit::{
    ArchiveBuilder, GlobalIniBuilder, TestContainer, TestEntry, p4kx, screens_sample, test_key,
};
use serde_json::{Value, json};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

pub(super) fn compare(path: &Path, command: &[&str], args: &[&str]) -> Result {
    let run = |values: bool| -> Result<(Value, std::process::ExitStatus, Vec<u8>)> {
        let mut cli = p4kx()?;
        cli.args(["--json", "--key", &test_key().to_hex()])
            .args(command)
            .arg(path)
            .args(args);
        if values {
            cli.args(["--provenance", "values-only"]);
        }
        let output = cli.output()?;
        assert!(
            !output.stdout.is_empty(),
            "{command:?} {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok((
            serde_json::from_slice(&output.stdout)?,
            output.status,
            output.stderr,
        ))
    };
    let (mut checked, expected, warnings) = run(false)?;
    let (mut plain, actual, diagnostics) = run(true)?;
    assert_eq!(expected, actual, "{command:?} exit code");
    if command == ["grep"] {
        assert_eq!(
            grep_notes(&warnings)?,
            grep_notes(&diagnostics)?,
            "grep notes and counts"
        );
    } else {
        assert_eq!(warnings, diagnostics, "{command:?} diagnostics");
    }
    assert_eq!(
        plain.get("evidence"),
        Some(&json!("unassessed")),
        "{command:?} {args:?}"
    );
    assert!(checked.get("evidence").is_none(), "{command:?} checked");
    if command == ["bnk", "objects"] {
        strip_checked_object_sources(&mut checked)?;
    }
    strip(&mut checked, false);
    strip(&mut plain, true);
    if command == ["grep"] {
        for report in [&mut checked, &mut plain] {
            report.as_object_mut().ok_or("report")?.remove("elapsed_ms");
        }
    }
    assert_eq!(plain, checked, "{command:?} {args:?}");
    Ok(())
}

fn strip_checked_object_sources(checked: &mut Value) -> Result {
    let objects = checked
        .get_mut("objects")
        .and_then(Value::as_array_mut)
        .ok_or("objects")?;
    let mut removed = false;
    for row in objects {
        let item = row.as_object_mut().ok_or("object")?;
        for key in ["source_fields", "node_fields"] {
            removed |= item.remove(key).is_some();
        }
    }
    assert!(removed, "the checked objects must include source fields");
    Ok(())
}

fn grep_notes(stderr: &[u8]) -> Result<(&str, &str)> {
    let (counts, timed) = std::str::from_utf8(stderr)?
        .rsplit_once(" Entries in ")
        .ok_or("grep statistics")?;
    let (seconds, hits) = timed.split_once(" s: ").ok_or("grep duration")?;
    seconds.parse::<f64>()?;
    Ok((counts, hits))
}

fn strip(data: &mut Value, plain: bool) {
    match data {
        Value::Array(values) => {
            for value in values {
                strip(value, plain);
            }
        }
        Value::Object(object) => {
            for name in [
                "fieldOrigins",
                "field_origins",
                "materialFieldOrigins",
                "headerOrigins",
                "provenance",
            ] {
                if plain {
                    assert!(!object.contains_key(name), "unexpected {name}");
                } else {
                    object.remove(name);
                }
            }
            if let Some(marker) = object.remove("evidence") {
                assert!(plain, "checked output should retain markers");
                assert_eq!(marker, json!("unassessed"), "explicit opt-out");
            }
            for value in object.values_mut() {
                strip(value, plain);
            }
        }
        _ => {}
    }
}

#[test]
fn values_only_preserves_queries_and_fallbacks() -> Result {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    let room = TestContainer::new().entry(TestEntry::stored("room.xml", b"<Room/>".to_vec()));
    ArchiveBuilder::new()
        .entry(TestEntry::zstd("Data/Game2.dcb", screens_sample().build()).encrypted())
        .entry(TestEntry::deflated("Data/room.socpak", room.build()).encrypted())
        .entry(
            TestEntry::zstd(
                "Data/Localization/english/global.ini",
                GlobalIniBuilder::new().text("title", "Line\\nTwo").build(),
            )
            .encrypted(),
        )
        .entry(TestEntry::zstd(
            "Data/Localization/german_(germany)/global.ini",
            GlobalIniBuilder::new().text("other", "Titel").build(),
        ))
        .write_to(&path)?;
    for (command, args) in [
        (&["loc", "languages"][..], &[][..]),
        (&["loc", "get"], &["title"]),
        (
            &["loc", "get"],
            &["title", "--lang", "de", "--fallback", "en"],
        ),
        (&["loc", "get"], &["@LOC_EMPTY"]),
        (&["dcb", "info"], &[]),
        (&["verify"], &[]),
        (&["socpak", "verify"], &["Data/room.socpak"]),
        (&["dcb", "fields"], &[]),
        (&["entity", "audio"], &["TEST_ScreenShip"]),
        (&["ui", "screens"], &["TEST_ScreenShip"]),
        (
            &["ui", "bindings"],
            &["libs/foundry/records/ui/buildingblocks/test/test_mfd"],
        ),
        (&["grep"], &["title", "--in", "loc", "--lang", "en"]),
        (&["socpak", "list"], &["Data/room.socpak"]),
    ] {
        compare(&path, command, args)?;
    }
    compare_plain_localization(&path)
}

fn compare_plain_localization(path: &Path) -> Result {
    let run = |extra: &[&str]| -> Result<std::process::Output> {
        Ok(p4kx()?
            .args(["--key", &test_key().to_hex(), "loc", "export"])
            .arg(path)
            .args(extra)
            .output()?)
    };
    let checked = run(&[])?;
    assert!(checked.status.success(), "{checked:?}");
    assert!(!checked.stdout.is_empty(), "expected localization rows");
    assert_eq!(
        checked,
        run(&["--provenance", "values-only"])?,
        "raw export"
    );
    Ok(())
}

#[test]
fn contradictory_receipts_fail_before_writing() -> Result {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("Data.p4k");
    let out = dir.path().join("receipt.json.zst");
    std::fs::write(&out, b"preserve")?;
    for (command, args) in [
        (&["cryxml"][..], &["--origin-out"][..]),
        (&["dcb", "query"], &["SELECT * FROM Test", "--origin-out"]),
        (&["loc", "export"], &["--out"]),
        (&["catalog"], &["--out"]),
        (&["catalog", "basetool"], &["--out"]),
        (&["media", "export"], &["--out"]),
        (&["entity", "audio"], &["TEST_ScreenShip", "--extract"]),
        (&["socpak", "extract"], &["Data/room.socpak", "--out"]),
        (&["actionmap", "export"], &["--origin-out"]),
        (&["compare"], &["other.p4k", "--report"]),
        (&["chf", "diff"], &["other.chf", "--origin-out"]),
    ] {
        let output = p4kx()?
            .args(["--provenance", "values-only"])
            .args(command)
            .arg(&path)
            .args(args)
            .arg(&out)
            .output()?;
        assert_eq!(output.status.code(), Some(2), "{command:?} invalid input");
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(
            message.contains("requires evidence"),
            "{command:?} {message}"
        );
        assert_eq!(std::fs::read(&out)?, b"preserve", "preserve existing file");
    }
    Ok(())
}
