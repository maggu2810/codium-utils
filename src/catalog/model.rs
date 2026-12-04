//! Format-independent domain model of the catalog.

use indexmap::{IndexMap, IndexSet};
use thiserror::Error;

use crate::id::ExtensionId;

#[derive(Debug, Clone, Default)]
pub struct Catalog {
    pub categories: IndexMap<String, Category>,
    pub extensions: IndexMap<ExtensionId, Extension>,
    pub bundles: IndexMap<String, Bundle>,
}

#[derive(Debug, Clone)]
pub struct Category {
    pub key: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Active,
    Deprecated,
}

#[derive(Debug, Clone)]
pub struct Extension {
    pub id: ExtensionId,
    pub name: Option<String>,
    pub category: String,
    pub description: Option<String>,
    pub why: Option<String>,
    pub notes: Option<String>,
    pub warning: Option<String>,
    pub status: Status,
    pub replaced_by: Vec<ExtensionId>,
    pub conflicts_with: Vec<ExtensionId>,
    pub system_packages: SystemPackages,
    /// Recommended `settings.json` entries.
    pub settings: IndexMap<String, serde_json::Value>,
    pub pre_release: bool,
    pub version: Option<String>,
    pub tags: Vec<String>,
}

impl Extension {
    pub fn display_name(&self) -> &str {
        self.name.as_deref().unwrap_or(self.id.as_str())
    }

    pub fn is_deprecated(&self) -> bool {
        self.status == Status::Deprecated
    }

    /// `settings` as lines of a JSON object body, ready to paste into
    /// `settings.json` (each line ends with a comma).
    pub fn settings_snippet(&self) -> Vec<String> {
        self.settings
            .iter()
            .map(|(k, v)| {
                let key = serde_json::to_string(k).unwrap_or_default();
                let value = serde_json::to_string(v).unwrap_or_default();
                format!("{key}: {value},")
            })
            .collect()
    }
}

/// Packages: operating system → (distribution id | package manager) → packages.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SystemPackages(pub IndexMap<String, IndexMap<String, Packages>>);

/// User-level installers usable besides the native package manager.
pub const USER_INSTALLERS: &[&str] = &["go", "cargo", "pipx"];

/// Packages for one distribution or package manager.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Packages {
    /// Packages of the native package manager (installed with `sudo`).
    pub native: Vec<String>,
    /// User-level installer (one of [`USER_INSTALLERS`]) → packages.
    pub user: IndexMap<String, Vec<String>>,
}

impl Packages {
    pub fn native(packages: &[&str]) -> Self {
        Self {
            native: packages.iter().map(|&p| p.to_owned()).collect(),
            user: IndexMap::new(),
        }
    }
}

impl SystemPackages {
    pub fn is_empty(&self) -> bool {
        self.0.values().all(IndexMap::is_empty)
    }
}

#[derive(Debug, Clone)]
pub struct Bundle {
    pub key: String,
    pub name: String,
    pub description: Option<String>,
    /// Mandatory members.
    pub extensions: Vec<ExtensionId>,
    pub optional: Vec<ExtensionId>,
    pub includes: Vec<String>,
    pub removes: Vec<ExtensionId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Membership {
    Mandatory,
    Optional,
}

/// Result of combining several bundles including their `includes`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResolvedBundles {
    /// All involved bundle keys (requested and included), in resolution order.
    pub bundles: Vec<String>,
    /// Members; mandatory in any bundle wins over optional.
    pub members: IndexMap<ExtensionId, Membership>,
    pub removes: IndexSet<ExtensionId>,
}

impl ResolvedBundles {
    pub fn mandatory(&self) -> impl Iterator<Item = &ExtensionId> {
        self.members
            .iter()
            .filter(|(_, m)| **m == Membership::Mandatory)
            .map(|(id, _)| id)
    }

    pub fn optional(&self) -> impl Iterator<Item = &ExtensionId> {
        self.members
            .iter()
            .filter(|(_, m)| **m == Membership::Optional)
            .map(|(id, _)| id)
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("unknown bundle `{0}`")]
pub struct UnknownBundle(pub String);

impl Catalog {
    pub fn extension(&self, id: &ExtensionId) -> Option<&Extension> {
        self.extensions.get(id)
    }

    pub fn bundle(&self, key: &str) -> Option<&Bundle> {
        self.bundles.get(key)
    }

    pub fn category_name<'a>(&'a self, key: &'a str) -> &'a str {
        self.categories.get(key).map_or(key, |c| c.name.as_str())
    }

    /// Bundles that directly list `id` as a member.
    pub fn bundles_of(&self, id: &ExtensionId) -> Vec<(&Bundle, Membership)> {
        self.bundles
            .values()
            .filter_map(|b| {
                if b.extensions.contains(id) {
                    Some((b, Membership::Mandatory))
                } else if b.optional.contains(id) {
                    Some((b, Membership::Optional))
                } else {
                    None
                }
            })
            .collect()
    }

    /// Combines the given bundles and everything they include (transitively).
    pub fn resolve_bundles<S: AsRef<str>>(
        &self,
        keys: &[S],
    ) -> Result<ResolvedBundles, UnknownBundle> {
        let mut order = IndexSet::new();
        for key in keys {
            self.collect_bundle(key.as_ref(), &mut order)?;
        }
        let mut resolved = ResolvedBundles {
            bundles: order.iter().cloned().collect(),
            ..ResolvedBundles::default()
        };
        for key in &order {
            let Some(bundle) = self.bundles.get(key) else {
                continue;
            };
            for id in &bundle.extensions {
                resolved.members.insert(id.clone(), Membership::Mandatory);
            }
            for id in &bundle.optional {
                resolved
                    .members
                    .entry(id.clone())
                    .or_insert(Membership::Optional);
            }
            resolved.removes.extend(bundle.removes.iter().cloned());
        }
        Ok(resolved)
    }

    fn collect_bundle(&self, key: &str, seen: &mut IndexSet<String>) -> Result<(), UnknownBundle> {
        let bundle = self
            .bundles
            .get(key)
            .ok_or_else(|| UnknownBundle(key.to_owned()))?;
        if seen.insert(key.to_owned()) {
            for inc in &bundle.includes {
                self.collect_bundle(inc, seen)?;
            }
        }
        Ok(())
    }
}
