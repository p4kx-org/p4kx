// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use clap::ValueEnum;
use p4kx_extraction::ProvenanceMode;

#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum ProvenanceArg {
    MarkersOnly,
    Full,
}

impl From<ProvenanceArg> for ProvenanceMode {
    fn from(mode: ProvenanceArg) -> Self {
        match mode {
            ProvenanceArg::MarkersOnly => Self::MarkersOnly,
            ProvenanceArg::Full => Self::Full,
        }
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;
    use p4kx_extraction::ProvenanceMode;

    use crate::cli::Cli;

    #[test]
    fn query_provenance_defaults_to_markers_and_catalog_accepts_full() -> Result<(), clap::Error> {
        let listing = Cli::try_parse_from(["p4kx", "list", "Data.p4k"])?;
        assert_eq!(
            ProvenanceMode::from(listing.provenance),
            ProvenanceMode::MarkersOnly
        );
        for words in [
            ["p4kx", "--provenance", "full", "catalog", "schema"],
            ["p4kx", "catalog", "schema", "--provenance", "full"],
        ] {
            let schema = Cli::try_parse_from(words)?;
            assert_eq!(
                ProvenanceMode::from(schema.provenance),
                ProvenanceMode::Full
            );
        }
        Ok(())
    }
}
