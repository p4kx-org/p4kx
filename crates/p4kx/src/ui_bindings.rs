// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::collections::BTreeMap;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

use anyhow::Result;
use p4kx_extraction::{BindingDeclarations, BindingValues, DataForgeEntry, Guid};
use p4kx_screens::{CanvasBindings, StyleBindings, canvas_record_index, style_record_index};

use crate::cli_provenance::ProvenanceArg;
use crate::{exit, json};

#[derive(Clone, Copy)]
pub(super) enum Selection<'a> {
    Canvas(&'a str),
    Style(&'a str),
}

pub(super) fn run(
    path: &Path,
    selection: Selection<'_>,
    as_json: bool,
    mode: ProvenanceArg,
) -> Result<ExitCode> {
    let archive = crate::key::open(path)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    let index = match selection {
        Selection::Canvas(canvas) => match canvas.parse::<u32>() {
            Ok(index) => index,
            Err(_) => canvas_record_index(&forge, canvas)?,
        },
        Selection::Style(style) => style_record_index(&forge, style)?,
    };
    if mode == ProvenanceArg::ValuesOnly {
        let data = match selection {
            Selection::Canvas(_) => BindingValues::canvas(&entry, &forge, index)?,
            Selection::Style(_) => BindingValues::style(&entry, &forge, index)?,
        };
        if as_json {
            json::print(&data)?;
        } else {
            print(
                data.record_index,
                data.guid,
                &data.record_path,
                &data.declarations,
            )?;
        }
    } else {
        let checked = mode.checked()?;
        match selection {
            Selection::Canvas(_) => emit(
                &CanvasBindings::read_with_provenance_mode(&entry, &forge, index, checked)?,
                as_json,
            )?,
            Selection::Style(_) => emit(
                &StyleBindings::read_with_provenance_mode(&entry, &forge, index, checked)?,
                as_json,
            )?,
        }
    }
    Ok(ExitCode::from(exit::SUCCESS))
}

fn emit<K>(bindings: &BindingDeclarations<K>, as_json: bool) -> Result<()> {
    if as_json {
        json::print(bindings)?;
    } else {
        print(
            bindings.record_index,
            bindings.guid,
            &bindings.record_path,
            &bindings.declarations,
        )?;
    }
    Ok(())
}

fn print(
    index: u32,
    guid: Guid,
    path: &str,
    declarations: &BTreeMap<String, serde_json::Value>,
) -> io::Result<()> {
    match write_text(index, guid, path, declarations) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result,
    }
}

fn write_text(
    index: u32,
    guid: Guid,
    path: &str,
    declarations: &BTreeMap<String, serde_json::Value>,
) -> io::Result<()> {
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(out, "{index}  {guid}  {path}")?;
    for (name, value) in declarations {
        writeln!(out, "{name}  {value}")?;
    }
    out.flush()
}
