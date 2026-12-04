//! Joins the installed extensions with the catalog.

use indexmap::IndexMap;
use serde::Serialize;

use crate::backend::InstalledExtension;
use crate::catalog::{Catalog, Extension};
use crate::id::ExtensionId;

/// Installed extensions, sorted by id.
#[derive(Debug, Clone, Default)]
pub struct Inventory {
    installed: IndexMap<ExtensionId, String>,
}

impl Inventory {
    pub fn new(list: Vec<InstalledExtension>) -> Self {
        let mut installed: IndexMap<_, _> = list.into_iter().map(|e| (e.id, e.version)).collect();
        installed.sort_keys();
        Self { installed }
    }

    pub fn is_installed(&self, id: &ExtensionId) -> bool {
        self.installed.contains_key(id)
    }

    pub fn version(&self, id: &ExtensionId) -> Option<&str> {
        self.installed.get(id).map(String::as_str)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&ExtensionId, &str)> {
        self.installed.iter().map(|(id, v)| (id, v.as_str()))
    }

    pub fn len(&self) -> usize {
        self.installed.len()
    }

    pub fn is_empty(&self) -> bool {
        self.installed.is_empty()
    }
}

/// Relation of an extension to the catalog and the installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Installed and in the catalog.
    Known,
    /// Installed, not in the catalog.
    Unknown,
    /// Installed and deprecated in the catalog.
    Deprecated,
    /// In the catalog, not installed.
    NotInstalled,
}

impl State {
    /// One-character marker, distinguishable without colours.
    pub fn marker(self) -> &'static str {
        match self {
            State::Known => "✓",
            State::Unknown => "?",
            State::Deprecated => "⚠",
            State::NotInstalled => " ",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Row<'a> {
    pub id: ExtensionId,
    pub version: Option<String>,
    pub entry: Option<&'a Extension>,
    pub state: State,
}

impl Row<'_> {
    pub fn display_name(&self) -> &str {
        self.entry.map_or(self.id.as_str(), Extension::display_name)
    }
}

pub fn state(catalog: &Catalog, inventory: &Inventory, id: &ExtensionId) -> State {
    match (inventory.is_installed(id), catalog.extension(id)) {
        (true, Some(e)) if e.is_deprecated() => State::Deprecated,
        (true, Some(_)) => State::Known,
        (true, None) => State::Unknown,
        (false, _) => State::NotInstalled,
    }
}

/// Row for a single extension, installed or not.
pub fn row<'a>(catalog: &'a Catalog, inventory: &Inventory, id: &ExtensionId) -> Row<'a> {
    Row {
        id: id.clone(),
        version: inventory.version(id).map(str::to_owned),
        entry: catalog.extension(id),
        state: state(catalog, inventory, id),
    }
}

/// All installed extensions.
pub fn installed_rows<'a>(catalog: &'a Catalog, inventory: &Inventory) -> Vec<Row<'a>> {
    inventory
        .iter()
        .map(|(id, _)| row(catalog, inventory, id))
        .collect()
}

/// All catalog extensions in catalog order (installed or not).
pub fn catalog_rows<'a>(catalog: &'a Catalog, inventory: &Inventory) -> Vec<Row<'a>> {
    catalog
        .extensions
        .keys()
        .map(|id| row(catalog, inventory, id))
        .collect()
}

/// Installed extensions that are deprecated in the catalog.
pub fn deprecated_installed<'a>(catalog: &'a Catalog, inventory: &Inventory) -> Vec<&'a Extension> {
    inventory
        .iter()
        .filter_map(|(id, _)| catalog.extension(id))
        .filter(|e| e.is_deprecated())
        .collect()
}
