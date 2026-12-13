// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Verifies checkout selection when multiple workspaces share an xtask binary.

use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::Result;

fn checkout(root: &Path, note: &str) -> Result<()> {
    fs::create_dir_all(root.join("xtask"))?;
    fs::create_dir_all(root.join("crates/p4kx-foundation"))?;
    fs::write(
        root.join("Cargo.toml"),
        "[workspace.package]\nversion = '1.0.0'\n",
    )?;
    fs::write(root.join("xtask/Cargo.toml"), "[package]\nname = 'xtask'\n")?;
    fs::write(
        root.join("crates/p4kx-foundation/Cargo.toml"),
        "[package]\nname = 'p4kx-foundation'\n",
    )?;
    fs::write(root.join("CHANGELOG.md"), format!("## [1.0.0]\n\n{note}\n"))?;
    Ok(())
}

fn notes(directory: &Path) -> Command {
    let binary = std::env::var_os("CARGO_BIN_EXE_xtask")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_xtask").into());
    let mut command = Command::new(binary);
    command
        .current_dir(directory)
        .env_remove("CARGO_MANIFEST_DIR")
        .args(["release-notes", "v1.0.0", "notes.md"]);
    command
}

#[test]
fn cargo_selects_the_manifest_even_from_another_checkout() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let selected = temp.path().join("selected");
    checkout(temp.path(), "caller notes")?;
    checkout(&selected, "selected notes")?;
    let output = notes(temp.path())
        .env("CARGO_MANIFEST_DIR", selected.join("xtask"))
        .output()?;
    assert!(output.status.success(), "{output:?}");
    let text = fs::read_to_string(temp.path().join("notes.md"))?;
    assert!(text.contains("selected notes"));
    assert!(!text.contains("caller notes"));
    Ok(())
}

#[test]
fn standalone_binary_uses_the_nearest_checkout() -> Result<()> {
    let temp = tempfile::tempdir()?;
    checkout(temp.path(), "outer notes")?;
    let nested = temp.path().join("nested");
    checkout(&nested, "inner notes")?;
    let directory = nested.join("crates");
    let output = notes(&directory).output()?;
    assert!(output.status.success(), "{output:?}");
    let text = fs::read_to_string(directory.join("notes.md"))?;
    assert!(text.contains("inner notes"));
    assert!(!text.contains("outer notes"));
    Ok(())
}

#[test]
fn invalid_manifest_and_unrelated_directory_cannot_write_notes() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let selected = temp.path().join("selected");
    checkout(&selected, "selected notes")?;
    let foreign = selected.join("foreign");
    fs::create_dir_all(foreign.join("xtask"))?;
    fs::write(foreign.join("Cargo.toml"), "[workspace]\n")?;
    fs::write(
        foreign.join("xtask/Cargo.toml"),
        "[package]\nname = 'xtask'\n",
    )?;
    let mut explicit = notes(&selected);
    explicit.env("CARGO_MANIFEST_DIR", foreign.join("xtask"));
    for (directory, mut command) in [
        (temp.path(), notes(temp.path())),
        (foreign.as_path(), notes(&foreign)),
        (selected.as_path(), explicit),
    ] {
        let output = command.output()?;
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("P4KX workspace"));
        assert!(!directory.join("notes.md").try_exists()?);
    }
    Ok(())
}
