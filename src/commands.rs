//! Implementation of the non-interactive subcommands.

use std::io::{BufRead, IsTerminal, Write};
use std::process::ExitCode;

use anyhow::{Context as _, Result, bail};
use serde::Serialize;

use crate::apply::{self, Event};
use crate::backend::{CodiumCli, ExtensionManager};
use crate::catalog::{self, Catalog, Membership, Severity};
use crate::cli::{BundleCommand, CatalogCommand, ConfigCommand, ConfirmArgs, ListArgs};
use crate::config::{CatalogChoice, Settings};
use crate::id::ExtensionId;
use crate::inventory::{self, Inventory, Row, State};
use crate::marketplace::{self, OpenVsx};
use crate::plan::{Intent, OptionalSelection, Plan, Planner};
use crate::platform::{InstallSet, Platform};
use crate::style::Style;

/// Exit code for "some actions of the plan failed".
pub const EXIT_PARTIAL: u8 = 3;

pub struct Context {
    pub settings: Settings,
    pub style: Style,
    pub platform: Platform,
    pub verbose: bool,
}

impl Context {
    pub fn new(settings: Settings, verbose: bool) -> Self {
        Self {
            style: Style::new(settings.color.value),
            platform: Platform::detect(),
            settings,
            verbose,
        }
    }

    /// Loads and validates the effective catalog; warnings go to stderr.
    pub fn catalog(&self) -> Result<Catalog> {
        let loaded = match &self.settings.catalog.value {
            CatalogChoice::Embedded => catalog::load_str(catalog::EMBEDDED, "<embedded>")?,
            CatalogChoice::File(path) => catalog::load_file(path)?,
        };
        if self.verbose {
            for w in &loaded.warnings {
                eprintln!("{}", self.style.yellow(&w.to_string()));
            }
        }
        Ok(loaded.catalog)
    }

    pub fn backend(&self) -> CodiumCli {
        CodiumCli::new(
            self.settings.codium.value.clone(),
            self.settings.extensions_dir.value.clone(),
        )
    }

    /// Version of VSCodium; `None` (warning with `--verbose`) if it cannot be found out.
    fn codium_version(&self) -> Option<String> {
        let reason = match self.backend().version() {
            Ok(Some(v)) => return Some(v),
            Ok(None) => "unexpected output of `--version`".to_owned(),
            Err(e) => e.to_string(),
        };
        if self.verbose {
            eprintln!(
                "{} unknown VSCodium version, compatibility of updates is not checked: {reason}",
                self.style.yellow("warning:")
            );
        }
        None
    }

    /// Open VSX client, or `None` when offline.
    pub fn market(&self) -> Option<OpenVsx> {
        (!self.settings.offline.value).then(|| {
            OpenVsx::new(
                &self.settings.gallery_url.value,
                marketplace::default_cache_path(),
                self.codium_version(),
            )
        })
    }

    fn require_market(&self, what: &str) -> Result<OpenVsx> {
        match self.market() {
            Some(m) => Ok(m),
            None => bail!("{what} needs network access, but offline mode is enabled"),
        }
    }

    pub fn inventory(&self, backend: &dyn ExtensionManager) -> Result<Inventory> {
        Ok(Inventory::new(
            backend
                .list_installed()
                .context("cannot list installed extensions")?,
        ))
    }
}

fn parse_ids(ids: &[String]) -> Result<Vec<ExtensionId>> {
    ids.iter()
        .map(|s| ExtensionId::parse(s).map_err(Into::into))
        .collect()
}

// ---------------------------------------------------------------------------
// list / show
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct JsonRow<'a> {
    id: &'a ExtensionId,
    name: Option<&'a str>,
    version: Option<&'a str>,
    state: State,
    category: Option<&'a str>,
    replaced_by: Vec<&'a ExtensionId>,
}

pub fn list(ctx: &Context, args: &ListArgs) -> Result<ExitCode> {
    if args.outdated {
        return list_outdated(ctx, args.json);
    }
    let catalog = ctx.catalog()?;
    let backend = ctx.backend();
    let inv = ctx.inventory(&backend)?;

    let bundle_members = match &args.bundle {
        Some(key) => Some(catalog.resolve_bundles(&[key])?.members),
        None => None,
    };
    if let Some(cat) = &args.category
        && !catalog.categories.contains_key(cat)
    {
        bail!("unknown category `{cat}`");
    }

    let rows: Vec<Row<'_>> = if args.available {
        inventory::catalog_rows(&catalog, &inv)
            .into_iter()
            .filter(|r| {
                r.state == State::NotInstalled && !r.entry.is_some_and(|e| e.is_deprecated())
            })
            .collect()
    } else {
        inventory::installed_rows(&catalog, &inv)
    };
    let rows: Vec<Row<'_>> = rows
        .into_iter()
        .filter(|r| !args.unknown || r.state == State::Unknown)
        .filter(|r| !args.deprecated || r.state == State::Deprecated)
        .filter(|r| {
            args.category
                .as_ref()
                .is_none_or(|c| r.entry.is_some_and(|e| &e.category == c))
        })
        .filter(|r| {
            bundle_members
                .as_ref()
                .is_none_or(|m| m.contains_key(&r.id))
        })
        .collect();

    if args.json {
        let json: Vec<JsonRow<'_>> = rows
            .iter()
            .map(|r| JsonRow {
                id: &r.id,
                name: r.entry.and_then(|e| e.name.as_deref()),
                version: r.version.as_deref(),
                state: r.state,
                category: r.entry.map(|e| e.category.as_str()),
                replaced_by: r
                    .entry
                    .map(|e| e.replaced_by.iter().collect())
                    .unwrap_or_default(),
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&json)?);
        return Ok(ExitCode::SUCCESS);
    }

    print_rows(ctx, &catalog, &rows);
    if !args.available && !args.unknown && !args.deprecated {
        let count = |s| rows.iter().filter(|r| r.state == s).count();
        println!(
            "\n{} installed: {} known, {} not in catalog, {} deprecated",
            rows.len(),
            count(State::Known),
            count(State::Unknown),
            count(State::Deprecated)
        );
        if count(State::Deprecated) > 0 {
            println!(
                "{}",
                ctx.style
                    .yellow("Run `codium-setup replace` to replace deprecated extensions.")
            );
        }
    }
    Ok(ExitCode::SUCCESS)
}

#[derive(Serialize)]
struct JsonOutdated<'a> {
    id: &'a ExtensionId,
    installed: &'a str,
    latest: &'a str,
}

fn list_outdated(ctx: &Context, json: bool) -> Result<ExitCode> {
    let market = ctx.require_market("--outdated")?;
    let catalog = ctx.catalog()?;
    let backend = ctx.backend();
    let inv = ctx.inventory(&backend)?;
    let ids: Vec<ExtensionId> = inv.iter().map(|(id, _)| id.clone()).collect();
    let infos = market.info_many(&ids);
    let mut outdated = Vec::new();
    for (id, result) in &infos {
        match result {
            Ok(Some(info)) => {
                let installed = inv.version(id).unwrap_or_default();
                let pre = catalog.extension(id).is_some_and(|e| e.pre_release);
                let latest = info.latest(pre);
                if marketplace::is_newer(latest, installed) {
                    outdated.push((id, installed, latest));
                }
            }
            Ok(None) => {
                if ctx.verbose {
                    eprintln!("{}", ctx.style.dim(&format!("{id}: not found on Open VSX")));
                }
            }
            Err(e) => eprintln!("{} {e}", ctx.style.yellow("warning:")),
        }
    }
    if json {
        let rows: Vec<JsonOutdated<'_>> = outdated
            .iter()
            .map(|(id, installed, latest)| JsonOutdated {
                id,
                installed,
                latest,
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&rows)?);
        return Ok(ExitCode::SUCCESS);
    }
    if outdated.is_empty() {
        println!("All {} installed extensions are up to date.", inv.len());
        return Ok(ExitCode::SUCCESS);
    }
    let w = outdated
        .iter()
        .map(|(id, ..)| id.as_str().len())
        .max()
        .unwrap_or(2);
    println!(
        "{}",
        ctx.style
            .bold(&format!("   {:<w$}  INSTALLED → LATEST", "ID"))
    );
    for (id, installed, latest) in &outdated {
        println!(
            "{}  {:<w$}  {installed} → {}",
            ctx.style.cyan("↑"),
            id.as_str(),
            ctx.style.green(latest)
        );
    }
    println!("\nRun `codium-setup update` to update all.");
    Ok(ExitCode::SUCCESS)
}

pub fn search(ctx: &Context, query: &str, limit: usize) -> Result<ExitCode> {
    let market = ctx.require_market("search")?;
    let catalog = ctx.catalog()?;
    let backend = ctx.backend();
    let inv = ctx.inventory(&backend)?;
    let results = market.search(query, limit)?;
    if results.is_empty() {
        println!("No results for `{query}`.");
        return Ok(ExitCode::SUCCESS);
    }
    let s = &ctx.style;
    for info in &results {
        let Some(id) = info.extension_id() else {
            continue;
        };
        let marker = if inv.is_installed(&id) {
            s.green("✓")
        } else {
            " ".into()
        };
        let mut tags = Vec::new();
        match catalog.extension(&id) {
            Some(e) if e.is_deprecated() => tags.push(s.yellow("deprecated in catalog")),
            Some(_) => tags.push(s.cyan("in catalog")),
            None => {}
        }
        if info.deprecated {
            tags.push(s.yellow("deprecated on Open VSX"));
        }
        println!(
            "{marker} {}  {}  {}",
            s.bold(id.as_str()),
            s.dim(&info.version),
            tags.join(", ")
        );
        let text = match (&info.display_name, &info.description) {
            (Some(n), Some(d)) => format!("{n} — {d}"),
            (Some(t), None) | (None, Some(t)) => t.clone(),
            (None, None) => String::new(),
        };
        if !text.is_empty() {
            println!("    {text}");
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn print_rows(ctx: &Context, catalog: &Catalog, rows: &[Row<'_>]) {
    let s = &ctx.style;
    let w_id = rows
        .iter()
        .map(|r| r.id.as_str().len())
        .max()
        .unwrap_or(2)
        .max(2);
    let w_ver = rows
        .iter()
        .map(|r| r.version.as_deref().map_or(1, str::len))
        .max()
        .unwrap_or(7)
        .max(7);
    println!(
        "{}",
        s.bold(&format!(
            "   {:<w_id$}  {:<w_ver$}  {}",
            "ID", "VERSION", "CATEGORY / NOTE"
        ))
    );
    for r in rows {
        let marker = match r.state {
            State::Known => s.green(r.state.marker()),
            State::Unknown => s.cyan(r.state.marker()),
            State::Deprecated => s.yellow(r.state.marker()),
            State::NotInstalled => r.state.marker().to_owned(),
        };
        let note = match (r.state, r.entry) {
            (_, Some(e)) if e.is_deprecated() => {
                let mut n = format!("deprecated ({})", catalog.category_name(&e.category));
                if !e.replaced_by.is_empty() {
                    n.push_str(&format!(" → {}", ids_joined(&e.replaced_by)));
                }
                s.yellow(&n)
            }
            (_, Some(e)) => catalog.category_name(&e.category).to_owned(),
            (_, None) => s.dim("not in catalog"),
        };
        println!(
            "{marker}  {:<w_id$}  {:<w_ver$}  {note}",
            r.id.as_str(),
            r.version.as_deref().unwrap_or("-"),
        );
    }
}

fn ids_joined(ids: &[ExtensionId]) -> String {
    ids.iter()
        .map(ExtensionId::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn show(ctx: &Context, id: &str) -> Result<ExitCode> {
    let id = ExtensionId::parse(id)?;
    let catalog = ctx.catalog()?;
    let backend = ctx.backend();
    let inv = ctx.inventory(&backend)?;
    let s = &ctx.style;
    let entry = catalog.extension(&id);

    let title = entry.map_or(id.as_str(), |e| e.display_name());
    println!("{}  ({id})", s.bold(title));
    if let Some(w) = entry.and_then(|e| e.warning.as_deref()) {
        println!("{}", s.red(&s.bold("⚠ WARNING:")));
        for line in w.trim().lines() {
            println!("  {}", s.red(line));
        }
    }
    let field = |k: &str, v: &str| println!("{:<12} {v}", s.bold(&format!("{k}:")));
    let block = |k: &str, v: &str| {
        println!("{}", s.bold(&format!("{k}:")));
        for line in v.trim().lines() {
            println!("  {line}");
        }
    };

    field(
        "Installed",
        &inv.version(&id)
            .map_or_else(|| "no".to_owned(), |v| format!("yes, version {v}")),
    );
    match entry {
        None => field("Catalog", "not in catalog"),
        Some(e) => {
            field("Category", catalog.category_name(&e.category));
            if e.is_deprecated() {
                let mut v = s.yellow("deprecated");
                if !e.replaced_by.is_empty() {
                    v.push_str(&format!(", replaced by {}", ids_joined(&e.replaced_by)));
                }
                field("Status", &v);
            }
            let bundles = catalog.bundles_of(&id);
            if !bundles.is_empty() {
                let list: Vec<String> = bundles
                    .iter()
                    .map(|(b, m)| match m {
                        Membership::Mandatory => b.key.clone(),
                        Membership::Optional => format!("{} (optional)", b.key),
                    })
                    .collect();
                field("Bundles", &list.join(", "));
            }
            if let Some(v) = &e.version {
                field("Pinned", v);
            }
            if e.pre_release {
                field("Channel", "pre-release");
            }
            if !e.tags.is_empty() {
                field("Tags", &e.tags.join(", "));
            }
            if !e.conflicts_with.is_empty() {
                field("Conflicts", &ids_joined(&e.conflicts_with));
            }
            if let Some(d) = &e.description {
                block("Description", d);
            }
            if let Some(w) = &e.why {
                block("Why", w);
            }
            if let Some(n) = &e.notes {
                block("Notes", n);
            }
            print_system_packages(ctx, &[e]);
            print_settings(ctx, e);
        }
    }
    if let Some(market) = ctx.market() {
        match market.info(&id) {
            Ok(Some(info)) => {
                let installed = inv.version(&id);
                let pre = entry.is_some_and(|e| e.pre_release);
                let latest = info.latest(pre);
                let mut v = latest.to_owned();
                if installed.is_some_and(|i| marketplace::is_newer(latest, i)) {
                    v.push_str(&format!("  {}", s.cyan("(update available)")));
                }
                field("Latest", &v);
                if let Some(i) = &info.incompatible {
                    field("Incompatible", &s.dim(&i.to_string()));
                }
                if let Some(p) = info.pre_release_version.as_deref().filter(|_| !pre) {
                    field("Pre-release", &s.dim(p));
                }
                if info.deprecated {
                    field("Open VSX", &s.yellow("marked as deprecated"));
                }
                if entry.and_then(|e| e.description.as_ref()).is_none()
                    && let Some(d) = &info.description
                {
                    block("Description (Open VSX)", d);
                }
            }
            Ok(None) => field("Latest", &s.dim("not found on Open VSX")),
            Err(e) => field("Latest", &s.dim(&format!("unavailable: {e}"))),
        }
        market.save_cache();
    }
    field(
        "Open VSX",
        &id.open_vsx_url(&ctx.settings.gallery_url.value),
    );
    Ok(ExitCode::SUCCESS)
}

/// Packages of several extensions on one platform.
struct PackageSummary<'a> {
    install: InstallSet,
    /// Extensions with `system_packages`, but none for this platform.
    unknown_for_platform: Vec<&'a str>,
}

impl<'a> PackageSummary<'a> {
    fn collect(platform: &Platform, entries: &[&'a catalog::Extension]) -> Self {
        let mut install = InstallSet::default();
        for e in entries {
            install.add_all(platform, &e.system_packages);
        }
        let unknown_for_platform = entries
            .iter()
            .filter(|e| {
                !e.system_packages.is_empty() && platform.select(&e.system_packages).is_empty()
            })
            .map(|e| e.id.as_str())
            .collect();
        Self {
            install,
            unknown_for_platform,
        }
    }

    fn is_empty(&self) -> bool {
        self.install.is_empty() && self.unknown_for_platform.is_empty()
    }
}

/// Prints the packages the given extensions need on this platform.
fn print_system_packages(ctx: &Context, entries: &[&catalog::Extension]) {
    let summary = PackageSummary::collect(&ctx.platform, entries);
    if summary.is_empty() {
        return;
    }
    println!(
        "{}",
        ctx.style
            .bold(&format!("System packages ({}):", ctx.platform.describe()))
    );
    for cmd in summary.install.commands() {
        match cmd {
            Ok(cmd) | Err(cmd) => println!("  {cmd}"),
        }
    }
    for id in summary.unknown_for_platform {
        println!(
            "  {}",
            ctx.style.dim(&format!(
                "{id}: needs native packages, none known for this platform"
            ))
        );
    }
}

/// Prints the recommended `settings.json` entries of an extension.
fn print_settings(ctx: &Context, e: &catalog::Extension) {
    let lines = e.settings_snippet();
    if lines.is_empty() {
        return;
    }
    println!(
        "{}",
        ctx.style
            .bold("Recommended settings (paste into settings.json):")
    );
    for l in lines {
        println!("  {l}");
    }
}

/// `system-packages`: install commands for the native packages of the
/// installed (or the given) extensions. Only commands go to stdout, so the
/// output can be run with `eval "$(codium-setup system-packages)"`.
pub fn system_packages(ctx: &Context, ids: &[String]) -> Result<ExitCode> {
    let catalog = ctx.catalog()?;
    let selected: Vec<ExtensionId> = if ids.is_empty() {
        let backend = ctx.backend();
        let inv = ctx.inventory(&backend)?;
        inv.iter().map(|(id, _)| id.clone()).collect()
    } else {
        ids.iter()
            .map(|s| ExtensionId::parse(s))
            .collect::<Result<_, _>>()?
    };
    let entries: Vec<&catalog::Extension> = selected
        .iter()
        .filter_map(|id| catalog.extension(id))
        .collect();
    let summary = PackageSummary::collect(&ctx.platform, &entries);
    if summary.is_empty() {
        eprintln!(
            "No system packages known for these extensions on {}.",
            ctx.platform.describe()
        );
        return Ok(ExitCode::SUCCESS);
    }
    for cmd in summary.install.commands() {
        match cmd {
            Ok(cmd) => println!("{cmd}"),
            Err(what) => eprintln!("{what} (no known install command)"),
        }
    }
    for id in &summary.unknown_for_platform {
        eprintln!(
            "{id}: needs native packages, none known for {}",
            ctx.platform.describe()
        );
    }
    Ok(ExitCode::SUCCESS)
}

// ---------------------------------------------------------------------------
// Mutating commands
// ---------------------------------------------------------------------------

pub fn change(ctx: &Context, intent: Intent, confirm: ConfirmArgs) -> Result<ExitCode> {
    let catalog = ctx.catalog()?;
    let backend = ctx.backend();
    let inv = ctx.inventory(&backend)?;
    let plan = Planner::plan(&catalog, &inv, intent.clone())?;
    let code = run_plan(ctx, &backend, &plan, confirm)?;

    if let Intent::ApplyBundles { bundles, optional } = &intent {
        let resolved = catalog.resolve_bundles(bundles)?;
        let entries: Vec<&catalog::Extension> = resolved
            .members
            .iter()
            .filter(|(id, m)| match (m, optional) {
                (Membership::Mandatory, _) | (_, OptionalSelection::All) => true,
                (Membership::Optional, OptionalSelection::Selected(sel)) => sel.contains(id),
                (Membership::Optional, OptionalSelection::None) => false,
            })
            .filter_map(|(id, _)| catalog.extension(id))
            .collect();
        println!();
        print_system_packages(ctx, &entries);
        let optional_left: Vec<&ExtensionId> = resolved
            .optional()
            .filter(|id| !inv.is_installed(id))
            .filter(|id| match optional {
                OptionalSelection::None => true,
                OptionalSelection::All => false,
                OptionalSelection::Selected(sel) => !sel.contains(id),
            })
            .collect();
        if !optional_left.is_empty() {
            println!(
                "{}",
                ctx.style.dim(&format!(
                    "Optional, not installed: {} (use --with or --with-optional)",
                    optional_left
                        .iter()
                        .map(|i| i.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
            );
        }
    }
    Ok(code)
}

pub fn print_plan(ctx: &Context, plan: &Plan, show_skipped: bool) {
    let s = &ctx.style;
    for n in &plan.notes {
        if n.starts_with("WARNING") {
            println!("{}", s.red(&s.bold(&format!("⚠ {n}"))));
        } else {
            println!("{} {n}", s.yellow("note:"));
        }
    }
    if show_skipped {
        for skip in &plan.skipped {
            println!(
                "{}",
                s.dim(&format!("skip       {}  ({})", skip.id, skip.reason))
            );
        }
    }
    for a in &plan.actions {
        println!("{a}");
    }
}

fn run_plan(
    ctx: &Context,
    backend: &dyn ExtensionManager,
    plan: &Plan,
    confirm: ConfirmArgs,
) -> Result<ExitCode> {
    let s = &ctx.style;
    print_plan(ctx, plan, ctx.verbose || confirm.dry_run);
    if plan.is_empty() {
        println!("Nothing to do.");
        return Ok(ExitCode::SUCCESS);
    }
    if confirm.dry_run {
        println!("{}", s.dim("Dry run: nothing changed."));
        return Ok(ExitCode::SUCCESS);
    }
    if !confirm.yes {
        if !std::io::stdin().is_terminal() {
            bail!("refusing to change extensions without confirmation; use --yes");
        }
        print!("Apply {} action(s)? [y/N] ", plan.actions.len());
        std::io::stdout().flush()?;
        let mut answer = String::new();
        std::io::stdin().lock().read_line(&mut answer)?;
        if !matches!(answer.trim(), "y" | "Y" | "yes") {
            println!("Aborted.");
            return Ok(ExitCode::FAILURE);
        }
    }

    let report = apply::apply(plan, backend, |event| match event {
        Event::Started {
            index,
            total,
            action,
        } => {
            print!("[{}/{total}] {action} … ", index + 1);
            let _ = std::io::stdout().flush();
        }
        Event::Finished { result, .. } => match result {
            Ok(()) => println!("{}", s.green("ok")),
            Err(_) => println!("{}", s.red("FAILED")),
        },
    });

    if report.is_success() {
        println!(
            "{}",
            s.green(&format!("Done: {} action(s) applied.", report.succeeded))
        );
        Ok(ExitCode::SUCCESS)
    } else {
        eprintln!(
            "{}",
            s.red(&format!(
                "{} of {} action(s) failed:",
                report.failed.len(),
                plan.actions.len()
            ))
        );
        for (action, err) in &report.failed {
            eprintln!("\n{} {action}\n{err}", s.red("✗"));
        }
        Ok(ExitCode::from(EXIT_PARTIAL))
    }
}

pub fn install(ctx: &Context, ids: &[String], confirm: ConfirmArgs) -> Result<ExitCode> {
    change(ctx, Intent::Install(parse_ids(ids)?), confirm)
}

pub fn remove(ctx: &Context, ids: &[String], confirm: ConfirmArgs) -> Result<ExitCode> {
    change(ctx, Intent::Remove(parse_ids(ids)?), confirm)
}

pub fn replace(ctx: &Context, ids: &[String], confirm: ConfirmArgs) -> Result<ExitCode> {
    let ids = if ids.is_empty() {
        None
    } else {
        Some(parse_ids(ids)?)
    };
    change(ctx, Intent::Replace(ids), confirm)
}

pub fn update(ctx: &Context, ids: &[String], confirm: ConfirmArgs) -> Result<ExitCode> {
    let ids = if ids.is_empty() {
        None
    } else {
        Some(parse_ids(ids)?)
    };
    change(ctx, Intent::Update(ids), confirm)
}

// ---------------------------------------------------------------------------
// bundle
// ---------------------------------------------------------------------------

pub fn bundle(ctx: &Context, cmd: &BundleCommand) -> Result<ExitCode> {
    match cmd {
        BundleCommand::List => bundle_list(ctx),
        BundleCommand::Show { bundle } => bundle_show(ctx, bundle),
        BundleCommand::Apply {
            bundles,
            with_optional,
            with,
            confirm,
        } => {
            let optional = if *with_optional {
                OptionalSelection::All
            } else if with.is_empty() {
                OptionalSelection::None
            } else {
                OptionalSelection::Selected(parse_ids(with)?)
            };
            change(
                ctx,
                Intent::ApplyBundles {
                    bundles: bundles.clone(),
                    optional,
                },
                *confirm,
            )
        }
    }
}

fn bundle_list(ctx: &Context) -> Result<ExitCode> {
    let catalog = ctx.catalog()?;
    let backend = ctx.backend();
    let inv = ctx.inventory(&backend)?;
    let s = &ctx.style;
    let w = catalog
        .bundles
        .keys()
        .map(String::len)
        .max()
        .unwrap_or(6)
        .max(6);
    println!(
        "{}",
        s.bold(&format!("{:<w$}  {:<9}  NAME", "BUNDLE", "INSTALLED"))
    );
    for b in catalog.bundles.values() {
        let r = catalog.resolve_bundles(&[&b.key])?;
        let mandatory: Vec<_> = r.mandatory().collect();
        let done = mandatory.iter().filter(|id| inv.is_installed(id)).count();
        let count = format!("{done}/{}", mandatory.len());
        let count = if done == mandatory.len() {
            s.green(&format!("{count:<9}"))
        } else {
            format!("{count:<9}")
        };
        println!("{:<w$}  {count}  {}", b.key, b.name);
        if let Some(d) = &b.description {
            println!("{:<w$}  {:<9}  {}", "", "", s.dim(d));
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn bundle_show(ctx: &Context, key: &str) -> Result<ExitCode> {
    let catalog = ctx.catalog()?;
    let backend = ctx.backend();
    let inv = ctx.inventory(&backend)?;
    let s = &ctx.style;
    let bundle = catalog
        .bundle(key)
        .with_context(|| format!("unknown bundle `{key}`"))?;
    let resolved = catalog.resolve_bundles(&[key])?;

    println!("{}  ({key})", s.bold(&bundle.name));
    if let Some(d) = &bundle.description {
        println!("{d}");
    }
    if resolved.bundles.len() > 1 {
        println!("Includes: {}", resolved.bundles[1..].join(", "));
    }
    let w = resolved
        .members
        .keys()
        .chain(&resolved.removes)
        .map(|i| i.as_str().len())
        .max()
        .unwrap_or(0);
    println!();
    for (id, m) in &resolved.members {
        let marker = if inv.is_installed(id) {
            s.green("✓")
        } else {
            " ".into()
        };
        let kind = match m {
            Membership::Mandatory => "         ".to_owned(),
            Membership::Optional => s.dim("optional "),
        };
        let name = catalog.extension(id).map_or("", |e| e.display_name());
        let warn = if catalog.extension(id).is_some_and(|e| e.warning.is_some()) {
            format!("  {}", s.red("⚠ see `show` warning"))
        } else {
            String::new()
        };
        println!("{marker} {kind}{:<w$}  {name}{warn}", id.as_str());
    }
    if !resolved.removes.is_empty() {
        println!("\n{}", s.bold("Removes:"));
        for id in &resolved.removes {
            let marker = if inv.is_installed(id) {
                s.yellow("⚠")
            } else {
                " ".into()
            };
            println!("{marker} {}", id.as_str());
        }
    }
    Ok(ExitCode::SUCCESS)
}

// ---------------------------------------------------------------------------
// catalog / config
// ---------------------------------------------------------------------------

pub fn catalog_cmd(ctx: &Context, cmd: &CatalogCommand) -> Result<ExitCode> {
    match cmd {
        CatalogCommand::Check { verify } => catalog_check(ctx, *verify),
        CatalogCommand::Path => {
            println!(
                "{}  ({})",
                ctx.settings.catalog.value, ctx.settings.catalog.origin
            );
            Ok(ExitCode::SUCCESS)
        }
        CatalogCommand::Default => {
            print!("{}", catalog::EMBEDDED);
            Ok(ExitCode::SUCCESS)
        }
        CatalogCommand::Schema => {
            println!(
                "{}",
                serde_json::to_string_pretty(&catalog::raw::json_schema())?
            );
            Ok(ExitCode::SUCCESS)
        }
        CatalogCommand::Export { all } => catalog_export(ctx, *all),
    }
}

fn catalog_check(ctx: &Context, verify: bool) -> Result<ExitCode> {
    let s = &ctx.style;
    let (text, origin) = match &ctx.settings.catalog.value {
        CatalogChoice::Embedded => (catalog::EMBEDDED.to_owned(), "<embedded>".to_owned()),
        CatalogChoice::File(p) => (
            std::fs::read_to_string(p).with_context(|| format!("cannot read {}", p.display()))?,
            p.display().to_string(),
        ),
    };
    let raw = match catalog::raw::parse(&text) {
        Ok(raw) => raw,
        Err(e) => {
            eprintln!("{} {origin}:\n{e}", s.red("error: cannot parse"));
            return Ok(ExitCode::FAILURE);
        }
    };
    let (cat, diagnostics) = catalog::build(raw);
    for d in &diagnostics {
        let line = d.to_string();
        match d.severity {
            Severity::Error => println!("{}", s.red(&line)),
            Severity::Warning => println!("{}", s.yellow(&line)),
        }
    }
    match cat {
        Some(cat) => {
            let (remote_errors, remote_warnings) = if verify {
                verify_on_open_vsx(ctx, &cat)?
            } else {
                (0, 0)
            };
            let warnings = diagnostics.len() + remote_warnings;
            if remote_errors > 0 {
                println!(
                    "{} {origin}: {remote_errors} id(s) not found on Open VSX, {warnings} warning(s)",
                    s.red("INVALID")
                );
                return Ok(ExitCode::FAILURE);
            }
            println!(
                "{} {origin}: {} categories, {} extensions, {} bundles, {warnings} warning(s){}",
                s.green("OK"),
                cat.categories.len(),
                cat.extensions.len(),
                cat.bundles.len(),
                if verify {
                    ", all ids verified on Open VSX"
                } else {
                    ""
                }
            );
            Ok(ExitCode::SUCCESS)
        }
        None => {
            let errors = diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
                .count();
            println!("{} {origin}: {errors} error(s)", s.red("INVALID"));
            Ok(ExitCode::FAILURE)
        }
    }
}

/// Checks every catalog id on Open VSX. Missing active extensions are
/// errors; missing deprecated ones and Open VSX deprecations are warnings.
fn verify_on_open_vsx(ctx: &Context, cat: &Catalog) -> Result<(usize, usize)> {
    let s = &ctx.style;
    let market = ctx.require_market("--verify")?;
    let ids: Vec<ExtensionId> = cat.extensions.keys().cloned().collect();
    let (mut errors, mut warnings) = (0, 0);
    for (id, result) in market.info_many(&ids) {
        let deprecated = cat.extension(&id).is_some_and(|e| e.is_deprecated());
        let loc = format!("extensions.\"{id}\"");
        match result {
            Ok(Some(info)) if info.deprecated && !deprecated => {
                warnings += 1;
                println!(
                    "{}",
                    s.yellow(&format!("warning: {loc}: marked as deprecated on Open VSX"))
                );
            }
            Ok(Some(_)) => {}
            Ok(None) if deprecated => {
                warnings += 1;
                println!(
                    "{}",
                    s.yellow(&format!(
                        "warning: {loc}: not found on Open VSX (deprecated entry)"
                    ))
                );
            }
            Ok(None) => {
                errors += 1;
                println!("{}", s.red(&format!("error: {loc}: not found on Open VSX")));
            }
            Err(e) => bail!("cannot verify {id}: {e}"),
        }
    }
    Ok((errors, warnings))
}

fn catalog_export(ctx: &Context, all: bool) -> Result<ExitCode> {
    let catalog = ctx.catalog()?;
    let backend = ctx.backend();
    let inv = ctx.inventory(&backend)?;
    let mut first = true;
    for (id, version) in inv.iter() {
        if !all && catalog.extension(id).is_some() {
            continue;
        }
        if !first {
            println!();
        }
        first = false;
        let category = catalog
            .extension(id)
            .map_or("TODO", |e| e.category.as_str());
        println!("# installed version: {version}");
        println!("[extensions.\"{id}\"]");
        println!("category = \"{category}\"");
        println!("why = \"TODO\"");
    }
    if first {
        eprintln!("All installed extensions are in the catalog.");
    }
    Ok(ExitCode::SUCCESS)
}

pub fn config_cmd(ctx: &Context, cmd: &ConfigCommand) -> Result<ExitCode> {
    match cmd {
        ConfigCommand::Show => {
            let st = &ctx.settings;
            let s = &ctx.style;
            let row = |k: &str, v: String, o: &dyn std::fmt::Display| {
                println!("{:<16} {v}  {}", s.bold(k), s.dim(&format!("({o})")));
            };
            match &st.config_file {
                Some(p) => println!("{:<16} {}", s.bold("config file"), p.display()),
                None => println!(
                    "{:<16} {}",
                    s.bold("config file"),
                    s.dim(&format!(
                        "none (looked for {})",
                        crate::config::config_dir()
                            .map(|d| d.join("config.toml").display().to_string())
                            .unwrap_or_else(|| "<no config dir>".into())
                    ))
                ),
            }
            row("catalog", st.catalog.value.to_string(), &st.catalog.origin);
            row("offline", st.offline.value.to_string(), &st.offline.origin);
            row(
                "codium",
                shlex::try_join(st.codium.value.iter().map(String::as_str))
                    .unwrap_or_else(|_| st.codium.value.join(" ")),
                &st.codium.origin,
            );
            row(
                "extensions_dir",
                st.extensions_dir
                    .value
                    .as_ref()
                    .map_or_else(|| "(codium default)".into(), |p| p.display().to_string()),
                &st.extensions_dir.origin,
            );
            row(
                "color",
                format!("{:?}", st.color.value).to_lowercase(),
                &st.color.origin,
            );
            row(
                "gallery_url",
                st.gallery_url.value.clone(),
                &st.gallery_url.origin,
            );
            println!("{:<16} {}", s.bold("platform"), ctx.platform.describe());
            Ok(ExitCode::SUCCESS)
        }
    }
}
