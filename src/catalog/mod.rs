//! Extension catalog: loading, validation and domain model.

mod build;
pub mod model;
pub mod raw;

use std::fmt;
use std::path::{Path, PathBuf};

use thiserror::Error;

pub use build::build;
pub use model::*;

/// The default catalog shipped with the binary.
pub const EMBEDDED: &str = include_str!("../../catalog/catalog.toml");

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
}

/// A validation finding with a human-readable location such as
/// `extensions."a.b".replaced_by`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub location: String,
    pub message: String,
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sev = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        write!(f, "{sev}: {}: {}", self.location, self.message)
    }
}

#[derive(Debug, Error)]
pub enum LoadError {
    #[error("cannot read catalog {path}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("cannot parse catalog {origin}:\n{source}")]
    Parse {
        origin: String,
        #[source]
        source: toml::de::Error,
    },
    #[error("catalog {origin} is invalid:\n{}", format_diagnostics(.diagnostics))]
    Invalid {
        origin: String,
        diagnostics: Vec<Diagnostic>,
    },
}

fn format_diagnostics(d: &[Diagnostic]) -> String {
    d.iter()
        .map(|d| format!("  {d}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A successfully loaded catalog plus non-fatal findings.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub catalog: Catalog,
    pub warnings: Vec<Diagnostic>,
}

/// Parses and validates catalog text. `origin` is used in messages.
pub fn load_str(text: &str, origin: &str) -> Result<Loaded, LoadError> {
    let raw = raw::parse(text).map_err(|source| LoadError::Parse {
        origin: origin.to_owned(),
        source,
    })?;
    let (catalog, diagnostics) = build(raw);
    match catalog {
        Some(catalog) => Ok(Loaded {
            catalog,
            warnings: diagnostics,
        }),
        None => Err(LoadError::Invalid {
            origin: origin.to_owned(),
            diagnostics: diagnostics
                .into_iter()
                .filter(|d| d.severity == Severity::Error)
                .collect(),
        }),
    }
}

pub fn load_file(path: &Path) -> Result<Loaded, LoadError> {
    let text = std::fs::read_to_string(path).map_err(|source| LoadError::Read {
        path: path.to_owned(),
        source,
    })?;
    load_str(&text, &path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_catalog_is_valid_without_warnings() {
        let loaded = load_str(EMBEDDED, "<embedded>").unwrap_or_else(|e| panic!("{e}"));
        assert!(loaded.warnings.is_empty(), "{:#?}", loaded.warnings);
        assert!(!loaded.catalog.bundles.is_empty());
    }

    #[test]
    fn json_schema_file_is_up_to_date() {
        let expected = serde_json::to_string_pretty(&raw::json_schema()).unwrap() + "\n";
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/catalog/catalog.schema.json");
        if std::env::var_os("UPDATE_SCHEMA").is_some() {
            std::fs::write(path, &expected).unwrap();
        }
        let actual = std::fs::read_to_string(path).unwrap_or_default();
        assert!(
            actual == expected,
            "catalog/catalog.schema.json is outdated; run `UPDATE_SCHEMA=1 cargo test`"
        );
    }
}
