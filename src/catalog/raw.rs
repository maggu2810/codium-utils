//! Serde structures mirroring the TOML catalog file 1:1.
//!
//! This is the only module that knows the on-disk format. It is converted
//! into the domain model by [`super::build`].

use indexmap::IndexMap;
use schemars::JsonSchema;
use serde::Deserialize;

/// Root of a catalog file.
#[derive(Debug, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(title = "codium-setup catalog")]
pub struct RawCatalog {
    /// Categories used to group extensions, keyed by a short identifier.
    #[serde(default)]
    pub categories: IndexMap<String, RawCategory>,
    /// Known extensions, keyed by their lower-case id `publisher.name`.
    #[serde(default)]
    pub extensions: IndexMap<String, RawExtension>,
    /// Bundles of extensions, keyed by a short identifier.
    #[serde(default)]
    pub bundles: IndexMap<String, RawBundle>,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RawCategory {
    /// Display name.
    pub name: String,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RawStatus {
    /// Normal, wanted extension (default).
    #[default]
    Active,
    /// Should be removed; see `replaced_by`.
    Deprecated,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RawExtension {
    /// Display name.
    pub name: Option<String>,
    /// Key of an entry in `[categories]`.
    pub category: String,
    /// What the extension does.
    pub description: Option<String>,
    /// Why we use it, or why it is deprecated.
    pub why: Option<String>,
    /// Free-form hints (setup, configuration).
    pub notes: Option<String>,
    /// Important caveat (privacy, licence, side effects); shown prominently
    /// and repeated in the plan before installation.
    pub warning: Option<String>,
    #[serde(default)]
    pub status: RawStatus,
    /// Successors of a deprecated extension.
    #[serde(default)]
    pub replaced_by: Vec<String>,
    /// Extensions that should not be installed together with this one.
    #[serde(default)]
    pub conflicts_with: Vec<String>,
    /// Packages needed: `<os>.<distribution or package manager> = [..]`
    /// (native packages), or a table with `native` and user-level
    /// installers (`go`, `cargo`, `pipx`).
    #[serde(default)]
    pub system_packages: IndexMap<String, IndexMap<String, RawPackages>>,
    /// Recommended `settings.json` entries (key → JSON value), shown as a
    /// snippet to paste into the user settings.
    #[serde(default)]
    pub settings: IndexMap<String, serde_json::Value>,
    /// Install the pre-release channel.
    #[serde(default)]
    pub pre_release: bool,
    /// Pin to this version.
    pub version: Option<String>,
    /// Free tags for search and filtering.
    #[serde(default)]
    pub tags: Vec<String>,
}

/// Packages for one distribution or package manager.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum RawPackages {
    /// Native packages only.
    Native(Vec<String>),
    /// `native` packages plus packages of user-level installers
    /// (`go`, `cargo`, `pipx`), e.g. when the distribution has no package.
    Sources(IndexMap<String, Vec<String>>),
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RawBundle {
    /// Display name.
    pub name: String,
    pub description: Option<String>,
    /// Mandatory extensions.
    #[serde(default)]
    pub extensions: Vec<String>,
    /// Optional extensions (offered, not preselected).
    #[serde(default)]
    pub optional: Vec<String>,
    /// Other bundles applied together with this one.
    #[serde(default)]
    pub includes: Vec<String>,
    /// Extensions uninstalled when this bundle is applied.
    #[serde(default)]
    pub removes: Vec<String>,
}

pub fn parse(text: &str) -> Result<RawCatalog, toml::de::Error> {
    toml::from_str(text)
}

/// JSON Schema of the catalog file, for editor support.
pub fn json_schema() -> serde_json::Value {
    serde_json::to_value(schemars::schema_for!(RawCatalog)).unwrap_or_default()
}
