// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use anyhow::Result;
use clap::ValueEnum;
use p4kx_extraction::{Assessment, EvidenceMode, EvidenceStatus, ProvenanceMode};

#[derive(Debug, thiserror::Error)]
#[error("this operation requires evidence, omit --provenance values-only")]
pub(crate) struct EvidenceRequired;

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub(crate) enum ProvenanceArg {
    MarkersOnly,
    Full,
    ValuesOnly,
}

impl ProvenanceArg {
    pub(crate) const fn evidence(self) -> EvidenceMode {
        match self {
            Self::ValuesOnly => EvidenceMode::ValuesOnly,
            Self::Full | Self::MarkersOnly => EvidenceMode::Checked,
        }
    }

    pub(crate) fn assess<T>(
        self,
        capture: impl FnOnce(ProvenanceMode) -> Result<T>,
    ) -> Result<Assessment<T>> {
        self.evidence().assess(|| capture(self.checked()?))
    }

    pub(crate) fn project<T, U>(
        self,
        values: impl FnOnce() -> T,
        checked: impl FnOnce(ProvenanceMode) -> Result<(T, U)>,
    ) -> Result<(T, Assessment<U>)> {
        if self == Self::ValuesOnly {
            return Ok((
                values(),
                Assessment::Skipped {
                    evidence: EvidenceStatus::Unassessed,
                },
            ));
        }
        let (data, proof) = checked(self.checked()?)?;
        Ok((data, Assessment::Checked(proof)))
    }

    pub(crate) fn checked(self) -> Result<ProvenanceMode> {
        match self {
            Self::MarkersOnly => Ok(ProvenanceMode::MarkersOnly),
            Self::Full => Ok(ProvenanceMode::Full),
            Self::ValuesOnly => Err(EvidenceRequired.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use anyhow::Context;
    use clap::{CommandFactory, Parser};
    use p4kx_extraction::EvidenceMode;
    use p4kx_extraction::ProvenanceMode;

    use crate::cli::Cli;

    #[test]
    fn every_command_inherits_the_documented_choice() -> anyhow::Result<()> {
        let mut cli = Cli::command();
        cli.build();
        let docs = include_str!("../../../docs/cli-json.md");
        let (_, section) = docs
            .split_once("### Values-only queries")
            .context("values-only contract")?;
        let (table, _) = section
            .split_once("Explicit receipts")
            .context("command matrix")?;
        for command in cli.get_subcommands().filter(|cmd| cmd.get_name() != "help") {
            let name = command.get_name();
            assert!(
                command
                    .get_arguments()
                    .any(|arg| arg.get_id() == "provenance"),
                "{name}"
            );
            if !command.has_subcommands() || matches!(name, "channels" | "catalog") {
                assert!(table.contains(&format!("`{name}`")), "{name}");
            }
            for child in command
                .get_subcommands()
                .filter(|cmd| cmd.get_name() != "help")
            {
                let route = format!("{name} {}", child.get_name());
                assert!(
                    child
                        .get_arguments()
                        .any(|arg| arg.get_id() == "provenance"),
                    "{route}"
                );
                assert!(table.contains(&format!("`{route}`")), "{route}");
            }
        }
        Ok(())
    }

    #[test]
    fn values_only_is_explicit_in_both_positions() -> anyhow::Result<()> {
        for words in [
            ["p4kx", "--provenance", "values-only", "list", "Data.p4k"],
            ["p4kx", "list", "Data.p4k", "--provenance", "values-only"],
        ] {
            let listing = Cli::try_parse_from(words)?;
            assert_eq!(listing.provenance.evidence(), EvidenceMode::ValuesOnly);
            assert!(listing.provenance.checked().is_err());
        }
        assert!(Cli::try_parse_from(["p4kx", "--provenance", "none", "list", "Data.p4k"]).is_err());
        Ok(())
    }

    #[test]
    fn query_provenance_defaults_to_markers_and_catalog_accepts_full() -> anyhow::Result<()> {
        let listing = Cli::try_parse_from(["p4kx", "list", "Data.p4k"])?;
        assert_eq!(listing.provenance.checked()?, ProvenanceMode::MarkersOnly);
        for words in [
            ["p4kx", "--provenance", "full", "catalog", "schema"],
            ["p4kx", "catalog", "schema", "--provenance", "full"],
        ] {
            let schema = Cli::try_parse_from(words)?;
            assert_eq!(schema.provenance.checked()?, ProvenanceMode::Full);
        }
        Ok(())
    }
}
