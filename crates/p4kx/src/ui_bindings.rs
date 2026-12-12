// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::process::ExitCode;

use anyhow::Result;
use p4kx_extraction::{BindingDeclarations, DataForgeEntry, ProvenanceMode};
use p4kx_screens::{CanvasBindings, StyleBindings, canvas_record_index, style_record_index};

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
    mode: ProvenanceMode,
) -> Result<ExitCode> {
    let archive = crate::key::open(path)?;
    let entry = DataForgeEntry::read(&archive)?;
    let forge = entry.open()?;
    match selection {
        Selection::Canvas(canvas) => {
            let index = match canvas.parse::<u32>() {
                Ok(index) => index,
                Err(_) => canvas_record_index(&forge, canvas)?,
            };
            emit(
                &CanvasBindings::read_with_provenance_mode(&entry, &forge, index, mode)?,
                as_json,
            )
        }
        Selection::Style(style) => {
            let index = style_record_index(&forge, style)?;
            emit(
                &StyleBindings::read_with_provenance_mode(&entry, &forge, index, mode)?,
                as_json,
            )
        }
    }
}

fn emit<K>(bindings: &BindingDeclarations<K>, as_json: bool) -> Result<ExitCode> {
    if as_json {
        json::print(bindings)?;
    } else if let Err(error) = print(bindings)
        && error.kind() != io::ErrorKind::BrokenPipe
    {
        return Err(error.into());
    }
    Ok(ExitCode::from(exit::SUCCESS))
}

fn print<K>(bindings: &BindingDeclarations<K>) -> io::Result<()> {
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "{}  {}  {}",
        bindings.record_index, bindings.guid, bindings.record_path
    )?;
    for (name, value) in &bindings.declarations {
        writeln!(out, "{name}  {value}")?;
    }
    out.flush()
}
