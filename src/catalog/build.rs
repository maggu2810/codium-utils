//! Conversion of the raw file structures into the validated domain model.

use indexmap::{IndexMap, IndexSet};

use super::model::{
    Bundle, Catalog, Category, Extension, Packages, Status, SystemPackages, USER_INSTALLERS,
};
use super::raw::{RawCatalog, RawPackages, RawStatus};
use super::{Diagnostic, Severity};
use crate::id::ExtensionId;

/// Known first-level keys of `system_packages`.
pub const KNOWN_OS: &[&str] = &["linux", "macos", "windows"];

fn packages(ctx: &mut Ctx, loc: &str, raw: RawPackages) -> Packages {
    match raw {
        RawPackages::Native(native) => Packages {
            native,
            user: IndexMap::new(),
        },
        RawPackages::Sources(mut sources) => {
            let native = sources.shift_remove("native").unwrap_or_default();
            for key in sources.keys() {
                if !USER_INSTALLERS.contains(&key.as_str()) {
                    ctx.error(
                        format!("{loc}.{key}"),
                        format!(
                            "unknown installer (known: native, {})",
                            USER_INSTALLERS.join(", ")
                        ),
                    );
                }
            }
            sources.retain(|k, _| USER_INSTALLERS.contains(&k.as_str()));
            Packages {
                native,
                user: sources,
            }
        }
    }
}

struct Ctx {
    diagnostics: Vec<Diagnostic>,
}

impl Ctx {
    fn error(&mut self, location: impl Into<String>, message: impl Into<String>) {
        self.push(Severity::Error, location.into(), message.into());
    }
    fn warning(&mut self, location: impl Into<String>, message: impl Into<String>) {
        self.push(Severity::Warning, location.into(), message.into());
    }
    fn push(&mut self, severity: Severity, location: String, message: String) {
        self.diagnostics.push(Diagnostic {
            severity,
            location,
            message,
        });
    }
}

/// Validates `raw` and converts it. Returns the catalog only if there are no
/// errors; the diagnostics contain all errors and warnings.
pub fn build(raw: RawCatalog) -> (Option<Catalog>, Vec<Diagnostic>) {
    let mut ctx = Ctx {
        diagnostics: Vec::new(),
    };
    let mut catalog = Catalog::default();

    for (key, cat) in raw.categories {
        catalog.categories.insert(
            key.clone(),
            Category {
                key,
                name: cat.name,
            },
        );
    }

    // Pass 1: extension ids, so references can be checked afterwards.
    let mut statuses: IndexMap<ExtensionId, Status> = IndexMap::new();
    let mut parsed_ids = Vec::with_capacity(raw.extensions.len());
    for (key, ext) in &raw.extensions {
        let loc = format!("extensions.\"{key}\"");
        match ExtensionId::parse(key) {
            Ok(id) if id.as_str() == key => {
                statuses.insert(id.clone(), status(ext.status));
                parsed_ids.push(Some(id));
            }
            Ok(id) => {
                ctx.error(loc, format!("id must be lower case (`{id}`)"));
                parsed_ids.push(None);
            }
            Err(e) => {
                ctx.error(loc, e.to_string());
                parsed_ids.push(None);
            }
        }
    }

    // Pass 2: extensions with references.
    for ((key, ext), id) in raw.extensions.into_iter().zip(parsed_ids) {
        let Some(id) = id else { continue };
        let loc = format!("extensions.\"{key}\"");
        if !catalog.categories.contains_key(&ext.category) {
            ctx.error(
                format!("{loc}.category"),
                format!("unknown category `{}`", ext.category),
            );
        }
        let st = status(ext.status);
        if st == Status::Active && !ext.replaced_by.is_empty() {
            ctx.error(
                format!("{loc}.replaced_by"),
                "only allowed with status = \"deprecated\"",
            );
        }
        let replaced_by = refs(&mut ctx, &statuses, &loc, "replaced_by", &ext.replaced_by);
        for r in &replaced_by {
            if r == &id {
                ctx.error(format!("{loc}.replaced_by"), "extension replaces itself");
            } else if statuses.get(r) == Some(&Status::Deprecated) {
                ctx.error(
                    format!("{loc}.replaced_by"),
                    format!("replacement `{r}` is deprecated itself"),
                );
            }
        }
        let conflicts_with = refs(
            &mut ctx,
            &statuses,
            &loc,
            "conflicts_with",
            &ext.conflicts_with,
        );
        let mut system_packages = IndexMap::new();
        for (os, by_source) in ext.system_packages {
            if !KNOWN_OS.contains(&os.as_str()) {
                ctx.warning(
                    format!("{loc}.system_packages.{os}"),
                    format!("unknown operating system (known: {})", KNOWN_OS.join(", ")),
                );
            }
            let by_source = by_source
                .into_iter()
                .map(|(source, raw)| {
                    let pkgs = packages(
                        &mut ctx,
                        &format!("{loc}.system_packages.{os}.{source}"),
                        raw,
                    );
                    (source, pkgs)
                })
                .collect();
            system_packages.insert(os, by_source);
        }
        catalog.extensions.insert(
            id.clone(),
            Extension {
                id,
                name: ext.name,
                category: ext.category,
                description: ext.description,
                why: ext.why,
                notes: ext.notes,
                warning: ext.warning,
                status: st,
                replaced_by,
                conflicts_with,
                system_packages: SystemPackages(system_packages),
                settings: ext.settings,
                pre_release: ext.pre_release,
                version: ext.version,
                tags: ext.tags,
            },
        );
    }

    // Bundles.
    let bundle_keys: IndexSet<String> = raw.bundles.keys().cloned().collect();
    for (key, b) in raw.bundles {
        let loc = format!("bundles.{key}");
        let extensions = refs(&mut ctx, &statuses, &loc, "extensions", &b.extensions);
        let optional = refs(&mut ctx, &statuses, &loc, "optional", &b.optional);
        let removes = refs(&mut ctx, &statuses, &loc, "removes", &b.removes);
        for id in extensions.iter().chain(&optional) {
            if statuses.get(id) == Some(&Status::Deprecated) {
                ctx.error(loc.clone(), format!("installs deprecated extension `{id}`"));
            }
        }
        for id in &optional {
            if extensions.contains(id) {
                ctx.error(
                    loc.clone(),
                    format!("`{id}` is both in `extensions` and `optional`"),
                );
            }
        }
        for id in &removes {
            if extensions.contains(id) || optional.contains(id) {
                ctx.error(loc.clone(), format!("`{id}` is both installed and removed"));
            }
        }
        for inc in &b.includes {
            if !bundle_keys.contains(inc) {
                ctx.error(format!("{loc}.includes"), format!("unknown bundle `{inc}`"));
            }
        }
        catalog.bundles.insert(
            key.clone(),
            Bundle {
                key,
                name: b.name,
                description: b.description,
                extensions,
                optional,
                includes: b.includes,
                removes,
            },
        );
    }

    check_include_cycles(&mut ctx, &catalog);

    for ext in catalog.extensions.values() {
        if ext.status == Status::Active && catalog.bundles_of(&ext.id).is_empty() {
            ctx.warning(
                format!("extensions.\"{}\"", ext.id),
                "active extension is not part of any bundle",
            );
        }
    }

    let has_errors = ctx
        .diagnostics
        .iter()
        .any(|d| d.severity == Severity::Error);
    ctx.diagnostics.sort_by_key(|d| d.severity);
    (
        if has_errors { None } else { Some(catalog) },
        ctx.diagnostics,
    )
}

fn status(s: RawStatus) -> Status {
    match s {
        RawStatus::Active => Status::Active,
        RawStatus::Deprecated => Status::Deprecated,
    }
}

/// Resolves a list of id references; every id must have its own entry.
fn refs(
    ctx: &mut Ctx,
    known: &IndexMap<ExtensionId, Status>,
    loc: &str,
    field: &str,
    ids: &[String],
) -> Vec<ExtensionId> {
    let mut out: Vec<ExtensionId> = Vec::with_capacity(ids.len());
    for s in ids {
        let loc = format!("{loc}.{field}");
        match ExtensionId::parse(s) {
            Ok(id) if !known.contains_key(&id) => {
                ctx.error(loc, format!("`{id}` has no [extensions] entry"));
            }
            Ok(id) if out.contains(&id) => {
                ctx.error(loc, format!("`{id}` is listed twice"));
            }
            Ok(id) => out.push(id),
            Err(e) => ctx.error(loc, e.to_string()),
        }
    }
    out
}

fn check_include_cycles(ctx: &mut Ctx, catalog: &Catalog) {
    fn visit(
        catalog: &Catalog,
        key: &str,
        stack: &mut Vec<String>,
        done: &mut IndexSet<String>,
    ) -> Option<Vec<String>> {
        if let Some(pos) = stack.iter().position(|k| k == key) {
            let mut cycle = stack[pos..].to_vec();
            cycle.push(key.to_owned());
            return Some(cycle);
        }
        if done.contains(key) {
            return None;
        }
        stack.push(key.to_owned());
        if let Some(b) = catalog.bundles.get(key) {
            for inc in &b.includes {
                if let Some(c) = visit(catalog, inc, stack, done) {
                    return Some(c);
                }
            }
        }
        stack.pop();
        done.insert(key.to_owned());
        None
    }

    let mut done = IndexSet::new();
    for key in catalog.bundles.keys() {
        let mut stack = Vec::new();
        if let Some(cycle) = visit(catalog, key, &mut stack, &mut done) {
            ctx.error(
                format!("bundles.{key}.includes"),
                format!("include cycle: {}", cycle.join(" → ")),
            );
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Severity, raw};
    use super::*;

    fn errors(text: &str) -> Vec<String> {
        let (_, d) = build(raw::parse(text).unwrap());
        d.into_iter()
            .filter(|d| d.severity == Severity::Error)
            .map(|d| d.to_string())
            .collect()
    }

    const BASE: &str = r#"
        [categories.c]
        name = "C"
        [extensions."a.one"]
        category = "c"
        [extensions."a.two"]
        category = "c"
        [extensions."a.old"]
        category = "c"
        status = "deprecated"
        replaced_by = ["a.one"]
        [bundles.b]
        name = "B"
        extensions = ["a.one"]
        optional = ["a.two"]
        removes = ["a.old"]
    "#;

    #[test]
    fn valid_catalog() {
        let (cat, d) = build(raw::parse(BASE).unwrap());
        assert!(d.is_empty(), "{d:#?}");
        let cat = cat.unwrap();
        let old = ExtensionId::parse("a.old").unwrap();
        assert!(cat.extension(&old).unwrap().is_deprecated());
    }

    #[test]
    fn unknown_user_installer_is_an_error() {
        let e = errors(&format!(
            "{BASE}\n[extensions.\"a.one\".system_packages]\nlinux.fedora = {{ native = [\"x\"], npm = [\"y\"] }}\n"
        ));
        assert_eq!(e.len(), 1, "{e:?}");
        assert!(e[0].contains("system_packages.linux.fedora.npm"), "{e:?}");
    }

    #[test]
    fn settings_snippet_is_json() {
        let text = r#"
            [categories.c]
            name = "C"
            [extensions."a.one"]
            category = "c"
            settings = { "x.path" = "", "x.flag" = true, "x.list" = ["a", 1] }
            [bundles.b]
            name = "B"
            extensions = ["a.one"]
        "#;
        let (cat, d) = build(raw::parse(text).unwrap());
        assert!(d.is_empty(), "{d:#?}");
        let cat = cat.unwrap();
        let e = cat
            .extension(&ExtensionId::parse("a.one").unwrap())
            .unwrap();
        assert_eq!(
            e.settings_snippet(),
            [
                r#""x.path": "","#,
                r#""x.flag": true,"#,
                r#""x.list": ["a",1],"#
            ]
        );
    }

    #[test]
    fn unknown_references() {
        let e = errors(&format!(
            "{BASE}\n[bundles.x]\nname = \"X\"\nextensions = [\"z.z\"]\nincludes = [\"nope\"]\n"
        ));
        assert!(
            e.iter()
                .any(|e| e.contains("`z.z` has no [extensions] entry")),
            "{e:?}"
        );
        assert!(
            e.iter().any(|e| e.contains("unknown bundle `nope`")),
            "{e:?}"
        );
    }

    #[test]
    fn replaced_by_rules() {
        let e = errors(
            r#"
            [categories.c]
            name = "C"
            [extensions."a.one"]
            category = "c"
            replaced_by = ["a.two"]
            [extensions."a.two"]
            category = "c"
            status = "deprecated"
            replaced_by = ["a.two"]
            "#,
        );
        assert!(
            e.iter().any(|e| e.contains("only allowed with status")),
            "{e:?}"
        );
        assert!(e.iter().any(|e| e.contains("replaces itself")), "{e:?}");
    }

    #[test]
    fn bundle_rules() {
        let e = errors(
            r#"
            [categories.c]
            name = "C"
            [extensions."a.one"]
            category = "c"
            [extensions."a.old"]
            category = "c"
            status = "deprecated"
            [bundles.b]
            name = "B"
            extensions = ["a.one", "a.old"]
            optional = ["a.one"]
            removes = ["a.one"]
            "#,
        );
        assert!(e.iter().any(|e| e.contains("installs deprecated")), "{e:?}");
        assert!(
            e.iter()
                .any(|e| e.contains("both in `extensions` and `optional`")),
            "{e:?}"
        );
        assert!(
            e.iter().any(|e| e.contains("both installed and removed")),
            "{e:?}"
        );
    }

    #[test]
    fn include_cycle() {
        let e = errors(
            r#"
            [bundles.a]
            name = "A"
            includes = ["b"]
            [bundles.b]
            name = "B"
            includes = ["a"]
            "#,
        );
        assert!(e.iter().any(|e| e.contains("include cycle")), "{e:?}");
    }

    #[test]
    fn upper_case_id_and_unknown_category() {
        let e = errors(
            "[extensions.\"A.One\"]\ncategory = \"x\"\n[extensions.\"b.two\"]\ncategory = \"x\"\n",
        );
        assert!(e.iter().any(|e| e.contains("lower case")), "{e:?}");
        assert!(
            e.iter().any(|e| e.contains("unknown category `x`")),
            "{e:?}"
        );
    }

    #[test]
    fn warnings() {
        let (cat, d) = build(
            raw::parse(
                r#"
                [categories.c]
                name = "C"
                [extensions."a.one"]
                category = "c"
                system_packages = { beos = { x = ["y"] } }
                "#,
            )
            .unwrap(),
        );
        assert!(cat.is_some());
        assert_eq!(d.len(), 2, "{d:#?}");
        assert!(d.iter().all(|d| d.severity == Severity::Warning));
    }

    #[test]
    fn resolve_bundles_mandatory_wins() {
        let (cat, _) = build(
            raw::parse(
                r#"
                [categories.c]
                name = "C"
                [extensions."a.one"]
                category = "c"
                [extensions."a.two"]
                category = "c"
                [bundles.x]
                name = "X"
                optional = ["a.one"]
                includes = ["y"]
                [bundles.y]
                name = "Y"
                extensions = ["a.one"]
                optional = ["a.two"]
                "#,
            )
            .unwrap(),
        );
        let cat = cat.unwrap();
        let r = cat.resolve_bundles(&["x"]).unwrap();
        assert_eq!(r.bundles, vec!["x", "y"]);
        let one = ExtensionId::parse("a.one").unwrap();
        let two = ExtensionId::parse("a.two").unwrap();
        assert_eq!(r.mandatory().collect::<Vec<_>>(), vec![&one]);
        assert_eq!(r.optional().collect::<Vec<_>>(), vec![&two]);
        assert!(cat.resolve_bundles(&["nope"]).is_err());
    }
}
