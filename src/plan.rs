//! Turns user intents into a concrete, ordered list of actions
//! (ADR 0006: plan → confirm → apply).

use std::fmt;

use indexmap::{IndexMap, IndexSet};
use thiserror::Error;

use crate::backend::InstallRequest;
use crate::catalog::{Catalog, UnknownBundle};
use crate::id::ExtensionId;
use crate::inventory::{Inventory, deprecated_installed};

/// Which optional bundle members to install.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum OptionalSelection {
    #[default]
    None,
    All,
    Selected(Vec<ExtensionId>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    Install(Vec<ExtensionId>),
    Remove(Vec<ExtensionId>),
    /// `None` = all installed deprecated extensions.
    Replace(Option<Vec<ExtensionId>>),
    ApplyBundles {
        bundles: Vec<String>,
        optional: OptionalSelection,
    },
    /// `None` = update all installed extensions.
    Update(Option<Vec<ExtensionId>>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Uninstall {
        id: ExtensionId,
        reason: String,
    },
    Install {
        request: InstallRequest,
        reason: String,
    },
    Update {
        id: ExtensionId,
    },
    UpdateAll,
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Action::Uninstall { id, reason } => write!(f, "uninstall  {id}  ({reason})"),
            Action::Install { request, reason } => {
                write!(f, "install    {}", request.id)?;
                if let Some(v) = &request.version {
                    write!(f, "@{v}")?;
                }
                if request.pre_release {
                    write!(f, " [pre-release]")?;
                }
                write!(f, "  ({reason})")
            }
            Action::Update { id } => write!(f, "update     {id}"),
            Action::UpdateAll => write!(f, "update     all installed extensions"),
        }
    }
}

impl Action {
    pub fn id(&self) -> Option<&ExtensionId> {
        match self {
            Action::Uninstall { id, .. } | Action::Update { id } => Some(id),
            Action::Install { request, .. } => Some(&request.id),
            Action::UpdateAll => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skip {
    pub id: ExtensionId,
    pub reason: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub actions: Vec<Action>,
    /// Requested but nothing to do (already installed, …).
    pub skipped: Vec<Skip>,
    /// Warnings worth showing before confirmation.
    pub notes: Vec<String>,
}

impl Plan {
    pub fn is_empty(&self) -> bool {
        self.actions.is_empty()
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PlanError {
    #[error(transparent)]
    UnknownBundle(#[from] UnknownBundle),
    #[error("`{id}` is not a member of the selected bundles")]
    NotInBundle { id: ExtensionId },
    #[error("`{0}` is not deprecated in the catalog; nothing to replace")]
    NotDeprecated(ExtensionId),
    #[error("`{0}` would be installed and uninstalled at the same time")]
    Conflict(ExtensionId),
}

pub struct Planner<'a> {
    catalog: &'a Catalog,
    inventory: &'a Inventory,
    uninstalls: IndexMap<ExtensionId, String>,
    installs: IndexMap<ExtensionId, (InstallRequest, String)>,
    updates: IndexSet<ExtensionId>,
    update_all: bool,
    skipped: IndexMap<ExtensionId, String>,
    notes: Vec<String>,
}

impl<'a> Planner<'a> {
    pub fn new(catalog: &'a Catalog, inventory: &'a Inventory) -> Self {
        Self {
            catalog,
            inventory,
            uninstalls: IndexMap::new(),
            installs: IndexMap::new(),
            updates: IndexSet::new(),
            update_all: false,
            skipped: IndexMap::new(),
            notes: Vec::new(),
        }
    }

    /// Convenience: plan a single intent.
    pub fn plan(
        catalog: &Catalog,
        inventory: &Inventory,
        intent: Intent,
    ) -> Result<Plan, PlanError> {
        let mut p = Planner::new(catalog, inventory);
        p.add(intent)?;
        Ok(p.finish())
    }

    pub fn add(&mut self, intent: Intent) -> Result<(), PlanError> {
        match intent {
            Intent::Install(ids) => {
                for id in ids {
                    if let Some(e) = self.catalog.extension(&id).filter(|e| e.is_deprecated()) {
                        let hint = if e.replaced_by.is_empty() {
                            String::new()
                        } else {
                            format!(", replaced by {}", join(&e.replaced_by))
                        };
                        self.notes
                            .push(format!("`{id}` is deprecated in the catalog{hint}"));
                    }
                    self.want_install(&id, "requested".into())?;
                }
            }
            Intent::Remove(ids) => {
                for id in ids {
                    self.want_uninstall(&id, "requested".into(), true)?;
                }
            }
            Intent::Replace(ids) => self.replace(ids)?,
            Intent::ApplyBundles { bundles, optional } => self.apply_bundles(&bundles, optional)?,
            Intent::Update(None) => self.update_all = true,
            Intent::Update(Some(ids)) => {
                for id in ids {
                    if !self.inventory.is_installed(&id) {
                        self.skip(&id, "not installed");
                    } else if let Some(v) =
                        self.catalog.extension(&id).and_then(|e| e.version.as_ref())
                    {
                        self.skip(&id, &format!("pinned to version {v} in the catalog"));
                    } else {
                        self.updates.insert(id);
                    }
                }
            }
        }
        Ok(())
    }

    fn replace(&mut self, ids: Option<Vec<ExtensionId>>) -> Result<(), PlanError> {
        let targets: Vec<ExtensionId> = match ids {
            Some(ids) => ids,
            None => deprecated_installed(self.catalog, self.inventory)
                .into_iter()
                .map(|e| e.id.clone())
                .collect(),
        };
        for id in targets {
            let entry = self
                .catalog
                .extension(&id)
                .filter(|e| e.is_deprecated())
                .ok_or_else(|| PlanError::NotDeprecated(id.clone()))?;
            if !self.inventory.is_installed(&id) {
                self.skip(&id, "not installed");
                continue;
            }
            let reason = if entry.replaced_by.is_empty() {
                "deprecated".to_owned()
            } else {
                format!("deprecated, replaced by {}", join(&entry.replaced_by))
            };
            self.want_uninstall(&id, reason, true)?;
            for new in &entry.replaced_by {
                self.want_install(new, format!("replaces {id}"))?;
            }
        }
        Ok(())
    }

    fn apply_bundles(
        &mut self,
        bundles: &[String],
        optional: OptionalSelection,
    ) -> Result<(), PlanError> {
        let resolved = self.catalog.resolve_bundles(bundles)?;
        let mut selected: Vec<ExtensionId> = resolved.mandatory().cloned().collect();
        match optional {
            OptionalSelection::None => {}
            OptionalSelection::All => selected.extend(resolved.optional().cloned()),
            OptionalSelection::Selected(ids) => {
                for id in ids {
                    if !resolved.members.contains_key(&id) {
                        return Err(PlanError::NotInBundle { id });
                    }
                    if !selected.contains(&id) {
                        selected.push(id);
                    }
                }
            }
        }

        for id in &selected {
            // Prefer a bundle where the extension is mandatory.
            let find = |pred: &dyn Fn(&crate::catalog::Bundle) -> bool| {
                resolved
                    .bundles
                    .iter()
                    .find(|b| self.catalog.bundle(b).is_some_and(pred))
            };
            let bundle = find(&|b| b.extensions.contains(id))
                .or_else(|| find(&|b| b.optional.contains(id)))
                .map_or("bundle", String::as_str);
            self.want_install(id, format!("bundle {bundle}"))?;
        }
        for id in &resolved.removes {
            self.want_uninstall(id, "removed by bundle".into(), false)?;
        }
        for dep in deprecated_installed(self.catalog, self.inventory) {
            if let Some(new) = dep.replaced_by.iter().find(|r| selected.contains(r)) {
                self.want_uninstall(&dep.id, format!("deprecated, replaced by {new}"), false)?;
            }
        }
        Ok(())
    }

    fn want_install(&mut self, id: &ExtensionId, reason: String) -> Result<(), PlanError> {
        if self.uninstalls.contains_key(id) {
            return Err(PlanError::Conflict(id.clone()));
        }
        if self.installs.contains_key(id) {
            return Ok(());
        }
        if self.inventory.is_installed(id) {
            self.skip(id, "already installed");
            return Ok(());
        }
        let entry = self.catalog.extension(id);
        let request = InstallRequest {
            id: id.clone(),
            version: entry.and_then(|e| e.version.clone()),
            pre_release: entry.is_some_and(|e| e.pre_release),
            force: false,
        };
        if let Some(w) = entry.and_then(|e| e.warning.as_deref()) {
            self.notes.push(format!(
                "WARNING `{id}`: {}",
                w.split_whitespace().collect::<Vec<_>>().join(" ")
            ));
        }
        self.installs.insert(id.clone(), (request, reason));
        Ok(())
    }

    /// `explicit`: the user asked for this id, so "not installed" is reported.
    fn want_uninstall(
        &mut self,
        id: &ExtensionId,
        reason: String,
        explicit: bool,
    ) -> Result<(), PlanError> {
        if self.installs.contains_key(id) {
            return Err(PlanError::Conflict(id.clone()));
        }
        if self.uninstalls.contains_key(id) {
            return Ok(());
        }
        if !self.inventory.is_installed(id) {
            if explicit {
                self.skip(id, "not installed");
            }
            return Ok(());
        }
        self.uninstalls.insert(id.clone(), reason);
        Ok(())
    }

    fn skip(&mut self, id: &ExtensionId, reason: &str) {
        self.skipped
            .entry(id.clone())
            .or_insert_with(|| reason.to_owned());
    }

    pub fn finish(mut self) -> Plan {
        // Conflict warnings against the state after the plan.
        let after: IndexSet<&ExtensionId> = self
            .inventory
            .iter()
            .map(|(id, _)| id)
            .filter(|id| !self.uninstalls.contains_key(*id))
            .chain(self.installs.keys())
            .collect();
        for id in self.installs.keys() {
            if let Some(e) = self.catalog.extension(id) {
                for c in e.conflicts_with.iter().filter(|c| after.contains(c)) {
                    self.notes.push(format!("`{id}` conflicts with `{c}`"));
                }
            }
        }

        let mut actions = Vec::new();
        actions.extend(
            self.uninstalls
                .into_iter()
                .map(|(id, reason)| Action::Uninstall { id, reason }),
        );
        actions.extend(
            self.installs
                .into_values()
                .map(|(request, reason)| Action::Install { request, reason }),
        );
        if self.update_all {
            actions.push(Action::UpdateAll);
        } else {
            actions.extend(self.updates.into_iter().map(|id| Action::Update { id }));
        }
        Plan {
            actions,
            skipped: self
                .skipped
                .into_iter()
                .map(|(id, reason)| Skip { id, reason })
                .collect(),
            notes: self.notes,
        }
    }
}

fn join(ids: &[ExtensionId]) -> String {
    ids.iter()
        .map(ExtensionId::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::InstalledExtension;
    use crate::catalog;

    const CATALOG: &str = r#"
        [categories.c]
        name = "C"
        [extensions."a.lsp"]
        category = "c"
        [extensions."a.cmake"]
        category = "c"
        [extensions."a.dbg"]
        category = "c"
        [extensions."a.warn"]
        category = "c"
        warning = """
        Sends data
        somewhere."""
        [extensions."a.pinned"]
        category = "c"
        version = "1.0.0"
        conflicts_with = ["a.dbg"]
        [extensions."old.lsp"]
        category = "c"
        status = "deprecated"
        replaced_by = ["a.lsp"]
        [extensions."old.pack"]
        category = "c"
        status = "deprecated"
        [bundles.cmake]
        name = "CMake"
        extensions = ["a.cmake"]
        [bundles.cpp]
        name = "C++"
        includes = ["cmake"]
        extensions = ["a.lsp"]
        optional = ["a.dbg", "a.pinned", "a.warn"]
        removes = ["old.pack"]
    "#;

    fn id(s: &str) -> ExtensionId {
        ExtensionId::parse(s).unwrap()
    }

    fn setup(installed: &[&str]) -> (Catalog, Inventory) {
        let cat = catalog::load_str(CATALOG, "test").unwrap().catalog;
        let inv = Inventory::new(
            installed
                .iter()
                .map(|i| InstalledExtension {
                    id: id(i),
                    version: "1.0".into(),
                })
                .collect(),
        );
        (cat, inv)
    }

    fn lines(plan: &Plan) -> Vec<String> {
        plan.actions.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn bundle_installs_mandatory_removes_and_replaces() {
        let (cat, inv) = setup(&["old.lsp", "old.pack", "a.cmake"]);
        let plan = Planner::plan(
            &cat,
            &inv,
            Intent::ApplyBundles {
                bundles: vec!["cpp".into()],
                optional: OptionalSelection::None,
            },
        )
        .unwrap();
        assert_eq!(
            lines(&plan),
            vec![
                "uninstall  old.pack  (removed by bundle)",
                "uninstall  old.lsp  (deprecated, replaced by a.lsp)",
                "install    a.lsp  (bundle cpp)",
            ]
        );
        assert_eq!(
            plan.skipped,
            vec![Skip {
                id: id("a.cmake"),
                reason: "already installed".into()
            }]
        );
    }

    #[test]
    fn bundle_optional_selection() {
        let (cat, inv) = setup(&[]);
        let plan = Planner::plan(
            &cat,
            &inv,
            Intent::ApplyBundles {
                bundles: vec!["cpp".into()],
                optional: OptionalSelection::Selected(vec![id("a.pinned")]),
            },
        )
        .unwrap();
        assert_eq!(
            lines(&plan),
            vec![
                "install    a.lsp  (bundle cpp)",
                "install    a.cmake  (bundle cmake)",
                "install    a.pinned@1.0.0  (bundle cpp)",
            ]
        );
        let err = Planner::plan(
            &cat,
            &inv,
            Intent::ApplyBundles {
                bundles: vec!["cmake".into()],
                optional: OptionalSelection::Selected(vec![id("a.dbg")]),
            },
        )
        .unwrap_err();
        assert_eq!(err, PlanError::NotInBundle { id: id("a.dbg") });
    }

    #[test]
    fn reason_prefers_mandatory_bundle() {
        let (cat, inv) = setup(&[]);
        let mut cat = cat;
        if let Some(b) = cat.bundles.get_mut("cmake") {
            b.extensions.push(id("a.dbg"));
        }
        let plan = Planner::plan(
            &cat,
            &inv,
            Intent::ApplyBundles {
                bundles: vec!["cpp".into()],
                optional: OptionalSelection::All,
            },
        )
        .unwrap();
        assert!(lines(&plan).contains(&"install    a.dbg  (bundle cmake)".to_owned()));
    }

    #[test]
    fn replace_all_deprecated() {
        let (cat, inv) = setup(&["old.lsp", "old.pack"]);
        let plan = Planner::plan(&cat, &inv, Intent::Replace(None)).unwrap();
        assert_eq!(
            lines(&plan),
            vec![
                "uninstall  old.lsp  (deprecated, replaced by a.lsp)",
                "uninstall  old.pack  (deprecated)",
                "install    a.lsp  (replaces old.lsp)",
            ]
        );
        let err = Planner::plan(&cat, &inv, Intent::Replace(Some(vec![id("a.lsp")]))).unwrap_err();
        assert_eq!(err, PlanError::NotDeprecated(id("a.lsp")));
    }

    #[test]
    fn install_remove_conflict_and_skips() {
        let (cat, inv) = setup(&["a.dbg"]);
        let mut p = Planner::new(&cat, &inv);
        p.add(Intent::Install(vec![
            id("x.unknown"),
            id("a.dbg"),
            id("a.pinned"),
        ]))
        .unwrap();
        assert_eq!(
            p.add(Intent::Remove(vec![id("x.unknown")])),
            Err(PlanError::Conflict(id("x.unknown")))
        );
        p.add(Intent::Remove(vec![id("a.lsp")])).unwrap();
        let plan = p.finish();
        assert_eq!(
            lines(&plan),
            vec![
                "install    x.unknown  (requested)",
                "install    a.pinned@1.0.0  (requested)"
            ]
        );
        assert_eq!(plan.skipped.len(), 2);
        assert_eq!(plan.notes, vec!["`a.pinned` conflicts with `a.dbg`"]);
    }

    #[test]
    fn updates() {
        let (cat, inv) = setup(&["a.lsp", "a.pinned"]);
        let plan = Planner::plan(
            &cat,
            &inv,
            Intent::Update(Some(vec![id("a.lsp"), id("a.pinned"), id("a.dbg")])),
        )
        .unwrap();
        assert_eq!(lines(&plan), vec!["update     a.lsp"]);
        assert_eq!(plan.skipped.len(), 2);
        let plan = Planner::plan(&cat, &inv, Intent::Update(None)).unwrap();
        assert_eq!(plan.actions, vec![Action::UpdateAll]);
    }

    #[test]
    fn installing_deprecated_adds_note() {
        let (cat, inv) = setup(&[]);
        let plan = Planner::plan(&cat, &inv, Intent::Install(vec![id("a.warn")])).unwrap();
        assert_eq!(plan.notes, vec!["WARNING `a.warn`: Sends data somewhere."]);
        let plan = Planner::plan(&cat, &inv, Intent::Install(vec![id("old.lsp")])).unwrap();
        assert_eq!(plan.actions.len(), 1);
        assert_eq!(
            plan.notes,
            vec!["`old.lsp` is deprecated in the catalog, replaced by a.lsp"]
        );
    }
}
