// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Launch Blender with the enabled package importer in a separate process.

use std::env;
use std::io;
use std::path::{self, Path, PathBuf};
use std::process::Command;

const OPEN: &str = include_str!("open_package.py");

fn executable() -> io::Result<PathBuf> {
    if let Some(configured) = env::var_os("P4KX_BLENDER") {
        let path = PathBuf::from(configured);
        if !path.is_absolute() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "P4KX_BLENDER"));
        }
        return Ok(path);
    }
    #[cfg(windows)]
    if let Some(programs) = env::var_os("ProgramFiles") {
        let root = PathBuf::from(programs).join("Blender Foundation");
        for version in ["Blender 5.3", "Blender 5.2"] {
            let path = root.join(version).join("blender.exe");
            if path.is_absolute() && path.is_file() {
                return Ok(path);
            }
        }
    }
    #[cfg(target_os = "macos")]
    {
        let bundle = PathBuf::from("/Applications/Blender.app/Contents/MacOS/Blender");
        if bundle.is_file() {
            return Ok(bundle);
        }
    }
    env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|dir| dir.is_absolute())
        .map(|dir| {
            dir.join(if cfg!(windows) {
                "blender.exe"
            } else {
                "blender"
            })
        })
        .find(|path| path.is_file())
        .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
}

fn command(program: &Path, manifest: &Path) -> Command {
    let mut launch = Command::new(program);
    launch
        .args(["--disable-autoexec", "--python-expr", OPEN, "--"])
        .arg(manifest);
    launch
        .env_remove("P4KX_ARCHIVE_KEY")
        .env_remove("P4KX_KEY_FILE");
    launch
}

/// Opens a published package without evaluating paths as source code.
pub(crate) fn open(folder: &Path) -> io::Result<()> {
    let manifest = path::absolute(folder.join("scene.json"))?;
    std::fs::File::open(&manifest)?;
    let mut child = command(&executable()?, &manifest).spawn()?;
    std::thread::Builder::new()
        .name("blender-wait".to_owned())
        .spawn(move || {
            if let Err(error) = child.wait() {
                log::warn!("Blender: {error}");
            }
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn manifest_is_only_a_literal_argument() {
        let manifest = Path::new("ship 'quoted' & ä/scene.json");
        let command = super::command(Path::new("blender"), manifest);
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(
            args,
            [
                "--disable-autoexec",
                "--python-expr",
                super::OPEN,
                "--",
                manifest.to_str().expect("Unicode fixture")
            ]
        );
        assert!(!super::OPEN.contains("quoted"));
    }
}
