//! Rendering of the TUI.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table, Wrap};

use super::app::{App, Column, Item, LogKind, MarketState, Mode, View};
use crate::catalog::Membership;
use crate::id::ExtensionId;
use crate::inventory::State;
use crate::plan::Action;
use crate::platform::InstallSet;

const HIGHLIGHT: Style = Style::new().add_modifier(Modifier::REVERSED);

pub fn render(frame: &mut Frame<'_>, app: &mut App) {
    let [header, filter, body, status, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(5),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());

    render_header(frame, header, app);
    render_filter(frame, filter, app);
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(58), Constraint::Percentage(42)]).areas(body);
    let (left_col, right_col) = app.window();
    render_column(frame, left, app, left_col);
    render_column(frame, right, app, right_col);
    render_status(frame, status, app);
    render_footer(frame, footer, app);

    match &app.mode {
        Mode::Help => render_help(frame),
        Mode::ConfirmQuit => render_confirm_quit(frame, app),
        Mode::Plan { .. } => render_plan(frame, app),
        Mode::Applying(_) => render_applying(frame, app),
        Mode::Search(_) => render_search(frame, app),
        Mode::Normal | Mode::Filter => {}
    }
}

fn render_column(frame: &mut Frame<'_>, area: Rect, app: &mut App, column: Column) {
    let focused = app.focus() == column;
    match column {
        Column::List => render_items(frame, area, app, focused),
        Column::Bundles => render_bundles(frame, area, app, focused),
        Column::Members => render_bundle_detail(frame, area, app, focused),
        Column::Details => {
            let id = app.selected_extension();
            render_extension_detail(frame, area, app, id.as_ref(), focused);
        }
    }
}

/// Block of a pane; the focused one has a bold border and a `▸` marker.
fn pane_block(title: String, focused: bool) -> Block<'static> {
    let block = Block::default().borders(Borders::ALL);
    if focused {
        block
            .border_style(Style::new().bold())
            .title(Span::from(format!("▸{title}")).bold())
    } else {
        block.border_style(Style::new().dim()).title(title)
    }
}

/// Row highlight: reversed in the focused pane, bold otherwise.
fn row_highlight(focused: bool) -> Style {
    if focused {
        HIGHLIGHT
    } else {
        Style::new().add_modifier(Modifier::BOLD)
    }
}

fn render_header(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let mut spans = vec![
        Span::from(" codium-setup ").bold().reversed(),
        Span::raw(" "),
    ];
    for (i, v) in View::ALL.iter().enumerate() {
        let label = format!("[{}] {} ", i + 1, v.title());
        spans.push(if *v == app.view {
            Span::from(label).bold().underlined()
        } else {
            Span::from(label)
        });
    }
    let mut right = Vec::new();
    if let Some(label) = &app.catalog_label {
        right.push(Span::from(format!("catalog: {label}  ")).dim());
    }
    right.push(match &app.market_state {
        MarketState::Offline => Span::from("offline  ").dim(),
        MarketState::Loading => Span::from("Open VSX: loading…  ").dim(),
        MarketState::Ready => match app.outdated() {
            0 => Span::from("up to date  ").dim(),
            n => Span::from(format!("{n} update(s)  ")).cyan(),
        },
        MarketState::Failed(_) => Span::from("Open VSX: error  ").red(),
    });
    let pending = app.pending();
    right.push(if pending > 0 {
        Span::from(format!("{pending} pending ")).yellow().bold()
    } else {
        Span::from("no changes marked ").dim()
    });
    let [l, r] = Layout::horizontal([Constraint::Min(0), Constraint::Length(line_width(&right))])
        .areas(area);
    frame.render_widget(Line::from(spans), l);
    frame.render_widget(Line::from(right), r);
}

fn line_width(spans: &[Span<'_>]) -> u16 {
    u16::try_from(spans.iter().map(Span::width).sum::<usize>()).unwrap_or(u16::MAX)
}

fn render_filter(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let editing = matches!(app.mode, Mode::Filter);
    let mut spans = vec![Span::from(" Filter: ").dim()];
    if app.filter.is_empty() && !editing {
        spans.push(Span::from("(press /)").dim());
    } else {
        spans.push(Span::from(app.filter.clone()).bold());
    }
    if editing {
        spans.push(Span::from("▏").bold());
    }
    if app.view != View::Bundles {
        spans.push(Span::from("   Category: ").dim());
        spans.push(Span::from(
            app.category.as_deref().map_or("all".to_owned(), |c| {
                app.catalog.category_name(c).to_owned()
            }),
        ));
        spans.push(Span::from(" (c)").dim());
    }
    frame.render_widget(Line::from(spans), area);
}

fn state_style(state: State) -> Style {
    match state {
        State::Known => Style::new().green(),
        State::Unknown => Style::new().cyan(),
        State::Deprecated => Style::new().yellow(),
        State::NotInstalled => Style::new(),
    }
}

fn render_items(frame: &mut Frame<'_>, area: Rect, app: &mut App, focused: bool) {
    let items = app.items();
    let rows: Vec<Row<'_>> = items.iter().map(item_row).collect();
    let title = format!(" {} ({}) ", app.view.title(), items.len());
    let table = Table::new(
        rows,
        [
            Constraint::Length(2),
            Constraint::Min(10),
            Constraint::Length(version_width(&items)),
        ],
    )
    .header(Row::new(["", "Extension", "Version"]).bold())
    .block(pane_block(title, focused))
    .row_highlight_style(row_highlight(focused));
    frame.render_stateful_widget(table, area, &mut app.tables[app.view.index()]);
}

fn version_text(item: &Item) -> String {
    let v = item.version.clone().unwrap_or_default();
    match &item.latest {
        Some(l) => format!("{v}→{l}"),
        None => v,
    }
}

fn version_width(items: &[Item]) -> u16 {
    let w = items
        .iter()
        .map(|i| version_text(i).chars().count())
        .max()
        .unwrap_or(0);
    u16::try_from(w.clamp(7, 20)).unwrap_or(20)
}

fn item_row(item: &Item) -> Row<'static> {
    Row::new([marker_cell(item), name_cell(item), version_cell(item)])
}

/// Status marker of an extension: pending mark, update, or state.
fn marker_cell(item: &Item) -> Cell<'static> {
    match item.mark {
        Some(m) => Cell::from(m.marker()).magenta().bold(),
        None if item.latest.is_some() && item.state != State::Deprecated => Cell::from("↑").cyan(),
        None => Cell::from(item.state.marker()).style(state_style(item.state)),
    }
}

/// Extension id with deprecation and warning hints.
fn name_cell(item: &Item) -> Cell<'static> {
    let mut name = item.id.to_string();
    if item.state == State::Deprecated && !item.replaced_by.is_empty() {
        name.push_str(" →R");
    }
    if item.warned {
        Cell::from(format!("{name} ⚠")).red()
    } else if item.state == State::Deprecated {
        Cell::from(name).yellow()
    } else {
        Cell::from(name)
    }
}

/// Installed version, `old→new` when an update is available.
fn version_cell(item: &Item) -> Cell<'static> {
    if item.latest.is_some() {
        Cell::from(version_text(item)).cyan()
    } else {
        Cell::from(version_text(item)).dim()
    }
}

fn label(text: &str) -> Span<'static> {
    Span::from(format!("{text}: ")).bold()
}

fn paragraph_lines(lines: &mut Vec<Line<'static>>, title: &str, text: &str) {
    lines.push(Line::default());
    lines.push(Line::from(label(title)));
    for l in text.trim().lines() {
        lines.push(Line::from(l.to_owned()));
    }
}

fn render_extension_detail(
    frame: &mut Frame<'_>,
    area: Rect,
    app: &App,
    id: Option<&ExtensionId>,
    focused: bool,
) {
    let title = if focused {
        " Details (↑↓ scroll) ".to_owned()
    } else {
        " Details ".to_owned()
    };
    let block = pane_block(title, focused);
    let Some(id) = id else {
        frame.render_widget(Paragraph::new("Nothing selected").block(block), area);
        return;
    };
    let entry = app.catalog.extension(id);
    let mut lines: Vec<Line<'static>> = Vec::new();
    lines.push(Line::from(
        Span::from(entry.map_or(id.to_string(), |e| e.display_name().to_owned())).bold(),
    ));
    if entry.is_some_and(|e| e.name.is_some()) {
        lines.push(Line::from(id.to_string()).dim());
    }
    if let Some(w) = entry.and_then(|e| e.warning.as_deref()) {
        lines.push(Line::default());
        lines.push(Line::from(" ⚠ WARNING ").bold().reversed().red());
        for l in w.trim().lines() {
            lines.push(Line::from(l.to_owned()).red().bold());
        }
    }
    lines.push(Line::default());
    lines.push(Line::from(vec![
        label("Installed"),
        Span::raw(
            app.inventory
                .version(id)
                .map_or("no".to_owned(), |v| format!("yes, {v}")),
        ),
    ]));
    let info = app.market.get(id);
    if let Some(latest) = app.latest_if_newer(id) {
        lines.push(Line::from(vec![
            label("Latest"),
            Span::from(format!("{latest} (update available)")).cyan(),
        ]));
    }
    if let Some(i) = info.and_then(|i| i.incompatible.as_ref()) {
        lines.push(Line::from(vec![
            label("Incompatible"),
            Span::from(i.to_string()).dim(),
        ]));
    }
    if info.is_some_and(|i| i.deprecated) {
        lines.push(Line::from("Marked as deprecated on Open VSX").yellow());
    }
    match entry {
        None => {
            lines.push(Line::from("Not in catalog").cyan());
            if let Some(d) = info.and_then(|i| i.description.as_deref()) {
                paragraph_lines(&mut lines, "Description (Open VSX)", d);
            }
        }
        Some(e) => {
            lines.push(Line::from(vec![
                label("Category"),
                Span::raw(app.catalog.category_name(&e.category).to_owned()),
            ]));
            if e.is_deprecated() {
                let mut s = "deprecated".to_owned();
                if !e.replaced_by.is_empty() {
                    s.push_str(&format!(
                        " → {}",
                        e.replaced_by
                            .iter()
                            .map(ExtensionId::as_str)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
                lines.push(Line::from(vec![label("Status"), Span::from(s).yellow()]));
            }
            let bundles = app.catalog.bundles_of(id);
            if !bundles.is_empty() {
                let list = bundles
                    .iter()
                    .map(|(b, m)| match m {
                        Membership::Mandatory => b.key.clone(),
                        Membership::Optional => format!("{} (opt.)", b.key),
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                lines.push(Line::from(vec![label("Bundles"), Span::raw(list)]));
            }
            let install = InstallSet::for_platform(&app.platform, &e.system_packages);
            for cmd in install.commands() {
                let (Ok(text) | Err(text)) = cmd;
                lines.push(Line::from(vec![label("System"), Span::raw(text)]));
            }
            if let Some(d) = &e.description {
                paragraph_lines(&mut lines, "Description", d);
            }
            if let Some(w) = &e.why {
                paragraph_lines(&mut lines, "Why", w);
            }
            if let Some(n) = &e.notes {
                paragraph_lines(&mut lines, "Notes", n);
            }
            let settings = e.settings_snippet();
            if !settings.is_empty() {
                lines.push(Line::default());
                lines.push(Line::from(label("Recommended settings (settings.json)")));
                lines.extend(settings.into_iter().map(|l| Line::from(l).cyan()));
            }
        }
    }
    lines.push(Line::default());
    lines.push(Line::from(id.open_vsx_url(&app.gallery_url)).dim());
    let scroll = if focused { app.detail_scroll } else { 0 };
    frame.render_widget(
        Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: false })
            .scroll((scroll, 0)),
        area,
    );
}

fn render_bundles(frame: &mut Frame<'_>, area: Rect, app: &mut App, focused: bool) {
    let keys = app.bundle_keys();
    let rows: Vec<Row<'_>> = keys
        .iter()
        .filter_map(|k| app.catalog.bundle(k))
        .map(|b| {
            let r = app.catalog.resolve_bundles(&[&b.key]).unwrap_or_default();
            let mandatory: Vec<_> = r.mandatory().collect();
            let done = mandatory
                .iter()
                .filter(|id| app.inventory.is_installed(id))
                .count();
            let complete = done == mandatory.len();
            let outdated = r.members.keys().any(|id| app.latest_if_newer(id).is_some());
            let marked = app.bundle_marks.contains_key(&b.key);
            Row::new([
                if marked {
                    Cell::from("+").magenta().bold()
                } else if complete && outdated {
                    Cell::from("↑").cyan()
                } else if complete {
                    Cell::from("✓").green()
                } else {
                    Cell::from(" ")
                },
                Cell::from(b.name.clone()),
                Cell::from(format!("{done}/{}", mandatory.len())).dim(),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [
            Constraint::Length(2),
            Constraint::Min(10),
            Constraint::Length(6),
        ],
    )
    .header(Row::new(["", "Bundle", "Inst."]).bold())
    .block(pane_block(format!(" Bundles ({}) ", keys.len()), focused))
    .row_highlight_style(row_highlight(focused));
    frame.render_stateful_widget(table, area, &mut app.tables[2]);
}

fn render_bundle_detail(frame: &mut Frame<'_>, area: Rect, app: &mut App, focused: bool) {
    let block = pane_block(" Members ".to_owned(), focused);
    let Some(key) = app.selected_bundle() else {
        frame.render_widget(Paragraph::new("No bundle").block(block), area);
        return;
    };
    let Some(resolved) = app.resolved(&key) else {
        return;
    };
    let bundle = app.catalog.bundle(&key);
    let selection = app.bundle_marks.get(&key);

    let inner = block.inner(area);
    frame.render_widget(block, area);
    let desc_lines: Vec<Line<'static>> = bundle
        .into_iter()
        .flat_map(|b| {
            let mut v = vec![Line::from(b.name.clone()).bold()];
            if let Some(d) = &b.description {
                v.push(Line::from(d.clone()).dim());
            }
            if resolved.bundles.len() > 1 {
                v.push(Line::from(format!("includes: {}", resolved.bundles[1..].join(", "))).dim());
            }
            v
        })
        .collect();
    let desc_height = u16::try_from(desc_lines.len())
        .unwrap_or(0)
        .saturating_add(1);
    let removes_height = if resolved.removes.is_empty() {
        0
    } else {
        u16::try_from(resolved.removes.len())
            .unwrap_or(0)
            .saturating_add(2)
    };
    let [desc, members, removes] = Layout::vertical([
        Constraint::Length(desc_height),
        Constraint::Min(3),
        Constraint::Max(removes_height),
    ])
    .areas(inner);
    frame.render_widget(Paragraph::new(desc_lines).wrap(Wrap { trim: false }), desc);

    let items: Vec<Item> = resolved.members.keys().map(|id| app.item_for(id)).collect();
    let rows: Vec<Row<'_>> = resolved
        .members
        .iter()
        .zip(&items)
        .map(|((id, m), item)| {
            let check = match m {
                Membership::Mandatory => "[x]",
                Membership::Optional if selection.is_some_and(|s| s.contains(id)) => "[x]",
                Membership::Optional => "[ ]",
            };
            Row::new([
                Cell::from(check),
                marker_cell(item),
                name_cell(item),
                version_cell(item),
                Cell::from(match m {
                    Membership::Mandatory => "",
                    Membership::Optional => "opt",
                })
                .dim(),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [
            Constraint::Length(3),
            Constraint::Length(1),
            Constraint::Min(10),
            Constraint::Length(version_width(&items)),
            Constraint::Length(3),
        ],
    )
    // Without focus the member cursor is only shown once the user has been
    // in the member list (focus on members or details).
    .row_highlight_style(if focused {
        HIGHLIGHT
    } else if app.focus() == Column::Details {
        Style::new().add_modifier(Modifier::BOLD)
    } else {
        Style::new()
    });
    frame.render_stateful_widget(table, members, &mut app.members);

    if !resolved.removes.is_empty() {
        let mut lines = vec![Line::from("Removes:").bold()];
        for id in &resolved.removes {
            let installed = app.inventory.is_installed(id);
            lines.push(Line::from(vec![
                Span::from(if installed { "⚠ " } else { "  " }).yellow(),
                Span::from(id.to_string()).dim(),
            ]));
        }
        frame.render_widget(Paragraph::new(lines), removes);
    }
}

fn render_status(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let line = if let Some(s) = &app.status {
        Line::from(format!(" {s}"))
    } else {
        let dep = app.deprecated_installed();
        let outdated = app.outdated();
        if dep > 0 {
            Line::from(format!(
                " ⚠ {dep} deprecated extension(s) installed — press R to replace all"
            ))
            .yellow()
        } else if outdated > 0 {
            Line::from(format!(
                " ↑ {outdated} update(s) available on Open VSX — press U to update all"
            ))
            .cyan()
        } else if let MarketState::Failed(e) = &app.market_state {
            Line::from(format!(" Open VSX: {e}")).red()
        } else {
            Line::default()
        }
    };
    frame.render_widget(line, area);
}

fn render_footer(frame: &mut Frame<'_>, area: Rect, app: &App) {
    let keys: &[(&str, &str)] = match (&app.mode, app.view, app.focus()) {
        (Mode::Filter, ..) => &[("type", "filter"), ("Enter", "done"), ("Esc", "clear")],
        (Mode::Search(s), ..) if s.editing => {
            &[("type", "query"), ("Enter", "search"), ("Esc", "close")]
        }
        (Mode::Search(_), ..) => &[
            ("i/Space", "mark install"),
            ("/", "new query"),
            ("o", "open"),
            ("Esc", "close"),
        ],
        (_, _, Column::Details) => &[
            ("↑↓", "scroll"),
            ("←", "back"),
            ("i/d/r/u", "mark"),
            ("o", "open"),
            ("a", "apply"),
            ("?", "help"),
        ],
        (_, View::Bundles, Column::Members) => &[
            ("Space", "toggle optional"),
            ("→", "details"),
            ("←", "back"),
            ("i/d/u", "mark"),
            ("a", "apply"),
            ("?", "help"),
        ],
        (_, View::Bundles, _) => &[
            ("Space", "mark bundle"),
            ("→", "members"),
            ("a", "apply"),
            ("x", "clear"),
            ("?", "help"),
            ("q", "quit"),
        ],
        _ => &[
            ("i", "install"),
            ("d", "remove"),
            ("r", "replace"),
            ("u", "update"),
            ("a", "apply"),
            ("/", "filter"),
            ("s", "search"),
            ("?", "help"),
            ("q", "quit"),
        ],
    };
    let mut spans = Vec::new();
    for (k, v) in keys {
        spans.push(Span::from(format!(" {k} ")).reversed());
        spans.push(Span::from(format!(" {v} ")));
    }
    frame.render_widget(Line::from(spans), area);
}

fn popup(frame: &mut Frame<'_>, width: u16, height: u16, title: &str) -> Rect {
    let area = frame
        .area()
        .centered(Constraint::Max(width), Constraint::Max(height));
    frame.render_widget(Clear, area);
    let block = Block::default()
        .borders(Borders::ALL)
        .title(format!(" {title} "))
        .bold();
    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
}

fn render_help(frame: &mut Frame<'_>) {
    let rows = [
        ("↑↓ j k PgUp PgDn g G", "navigate"),
        ("Tab 1 2 3", "switch view"),
        ("→ ← (l h)", "next / previous pane (column view)"),
        ("/", "filter by id, name, tag"),
        ("c", "cycle category filter"),
        ("i / d", "mark install / remove"),
        ("r / R", "mark replace / replace all deprecated"),
        ("u / U", "mark update / update all"),
        ("Space", "toggle mark (install, replace)"),
        ("Bundles: Space", "mark bundle"),
        ("Bundles: members", "Space selects optional members"),
        ("a or p", "show plan, then apply"),
        ("x", "clear all marks"),
        ("o", "open Open VSX page"),
        ("s", "search Open VSX, mark results to install"),
        ("q / Esc", "quit"),
    ];
    let inner = popup(
        frame,
        64,
        u16::try_from(rows.len()).unwrap_or(20) + 5,
        "Help",
    );
    let mut lines: Vec<Line<'_>> = rows
        .iter()
        .map(|(k, v)| Line::from(vec![Span::from(format!("{k:<22}")).bold(), Span::raw(*v)]))
        .collect();
    lines.push(Line::default());
    lines.push(Line::from("Markers: ✓ installed  ? not in catalog  ⚠ deprecated").dim());
    lines.push(Line::from("         ↑ update available on Open VSX").dim());
    lines.push(Line::from("         + install  - remove  ⇄ replace  ↻ update").dim());
    frame.render_widget(Paragraph::new(lines), inner);
}

fn render_confirm_quit(frame: &mut Frame<'_>, app: &App) {
    let inner = popup(frame, 50, 5, "Quit");
    frame.render_widget(
        Paragraph::new(Text::from(vec![
            Line::from(format!("Discard {} pending change(s)?", app.pending())),
            Line::default(),
            Line::from("y: quit   any other key: back").dim(),
        ])),
        inner,
    );
}

fn action_line(a: &Action) -> Line<'static> {
    let style = match a {
        Action::Uninstall { .. } => Style::new().red(),
        Action::Install { .. } => Style::new().green(),
        Action::Update { .. } | Action::UpdateAll => Style::new().cyan(),
    };
    Line::from(a.to_string()).style(style)
}

fn render_plan(frame: &mut Frame<'_>, app: &App) {
    let Mode::Plan { plan, scroll } = &app.mode else {
        return;
    };
    let area = frame.area();
    let inner = popup(
        frame,
        area.width.saturating_sub(4),
        area.height.saturating_sub(4),
        "Plan",
    );
    let mut lines: Vec<Line<'static>> = Vec::new();
    for n in &plan.notes {
        if n.starts_with("WARNING") {
            lines.push(Line::from(format!("⚠ {n}")).red().bold());
        } else {
            lines.push(Line::from(format!("note: {n}")).yellow());
        }
    }
    for a in &plan.actions {
        lines.push(action_line(a));
    }
    for s in &plan.skipped {
        lines.push(Line::from(format!("skip       {}  ({})", s.id, s.reason)).dim());
    }
    lines.push(Line::default());
    lines.push(if plan.is_empty() {
        Line::from("Nothing to do. Any key: back").bold()
    } else {
        Line::from(format!(
            "Enter/y: apply {} action(s)   Esc: back   ↑↓: scroll",
            plan.actions.len()
        ))
        .bold()
    });
    frame.render_widget(
        Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .scroll((*scroll, 0)),
        inner,
    );
}

fn render_applying(frame: &mut Frame<'_>, app: &App) {
    let Mode::Applying(state) = &app.mode else {
        return;
    };
    let area = frame.area();
    let finished = state
        .log
        .iter()
        .filter(|l| matches!(l.kind, LogKind::Ok | LogKind::Failed))
        .count()
        .min(state.total);
    let title = if state.done {
        "Applied".to_owned()
    } else {
        format!("Applying {finished}/{}", state.total)
    };
    let inner = popup(
        frame,
        area.width.saturating_sub(4),
        area.height.saturating_sub(4),
        &title,
    );
    let mut lines: Vec<Line<'static>> = Vec::new();
    for l in &state.log {
        let (mark, style) = match l.kind {
            LogKind::Running => ("…", Style::new().bold()),
            LogKind::Ok => ("✓", Style::new().green()),
            LogKind::Failed => ("✗", Style::new().red()),
            LogKind::Info => (" ", Style::new()),
        };
        lines.push(Line::from(format!("{mark} {}", l.text)).style(style));
        if let Some(d) = &l.detail {
            for dl in d.lines() {
                lines.push(Line::from(format!("    {dl}")).dim());
            }
        }
    }
    if state.done {
        lines.push(Line::default());
        lines.push(Line::from("Enter: close   ↑↓: scroll").bold());
    }
    // Keep the newest lines visible unless the user scrolled.
    let height = usize::from(inner.height);
    let auto = lines.len().saturating_sub(height);
    let scroll = if state.scroll == 0 {
        u16::try_from(auto).unwrap_or(u16::MAX)
    } else {
        state.scroll
    };
    frame.render_widget(Paragraph::new(lines).scroll((scroll, 0)), inner);
}

fn render_search(frame: &mut Frame<'_>, app: &mut App) {
    let area = frame.area();
    let inner = popup(
        frame,
        area.width.saturating_sub(4),
        area.height.saturating_sub(2),
        "Search Open VSX",
    );
    // Display data per result, computed before borrowing the search state
    // mutably; `None` for ids that cannot be parsed.
    let items: Vec<Option<Item>> = match &app.mode {
        Mode::Search(s) => s
            .results
            .iter()
            .map(|info| info.extension_id().map(|id| app.item_for(&id)))
            .collect(),
        _ => return,
    };
    let in_catalog: Vec<bool> = items
        .iter()
        .map(|i| {
            i.as_ref()
                .is_some_and(|i| app.catalog.extension(&i.id).is_some())
        })
        .collect();
    let Mode::Search(s) = &mut app.mode else {
        return;
    };
    let [query, body] = Layout::vertical([Constraint::Length(2), Constraint::Min(1)]).areas(inner);
    let mut q = vec![Span::from("Query: ").bold(), Span::raw(s.query.clone())];
    if s.editing {
        q.push(Span::from("▏").bold());
    }
    if s.loading {
        q.push(Span::from("   searching…").dim());
    }
    frame.render_widget(Line::from(q), query);

    if let Some(e) = &s.error {
        frame.render_widget(
            Paragraph::new(e.clone()).red().wrap(Wrap { trim: false }),
            body,
        );
        return;
    }
    if s.results.is_empty() {
        let hint = if s.editing || s.loading {
            ""
        } else {
            "No results."
        };
        frame.render_widget(Paragraph::new(hint).dim(), body);
        return;
    }
    let rows: Vec<Row<'_>> = s
        .results
        .iter()
        .zip(items.iter().zip(in_catalog))
        .map(|(info, (item, in_catalog))| {
            let marker = item.as_ref().map_or_else(|| Cell::from(" "), marker_cell);
            let mut text = info.display_name.clone().unwrap_or_default();
            if let Some(d) = &info.description {
                if !text.is_empty() {
                    text.push_str(" — ");
                }
                text.push_str(d);
            }
            let mut tags = Vec::new();
            if in_catalog {
                tags.push("catalog");
            }
            if info.deprecated {
                tags.push("deprecated");
            }
            Row::new([
                marker,
                Cell::from(info.id.clone()),
                Cell::from(info.version.clone()).dim(),
                Cell::from(tags.join(" ")).yellow(),
                Cell::from(text),
            ])
        })
        .collect();
    let table = Table::new(
        rows,
        [
            Constraint::Length(1),
            Constraint::Percentage(35),
            Constraint::Length(9),
            Constraint::Length(8),
            Constraint::Fill(1),
        ],
    )
    .row_highlight_style(if s.editing { Style::new() } else { HIGHLIGHT });
    frame.render_stateful_widget(table, body, &mut s.table);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::tests_support::app;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn screen(app: &mut App) -> String {
        let mut term = Terminal::new(TestBackend::new(80, 24)).unwrap();
        term.draw(|f| render(f, app)).unwrap();
        let buf = term.backend().buffer().clone();
        let mut out = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    fn key(app: &mut App, c: KeyCode) {
        app.on_key(KeyEvent::new(c, KeyModifiers::NONE));
    }

    #[test]
    fn installed_view_shows_deprecated_banner_and_details() {
        let mut app = app(&["old.lsp", "x.unknown"]);
        let s = screen(&mut app);
        assert!(s.contains("Installed (2)"), "{s}");
        assert!(s.contains("old.lsp →R"), "{s}");
        assert!(s.contains("press R to replace all"), "{s}");
        assert!(s.contains("Status: deprecated → a.lsp"), "{s}");
    }

    #[test]
    fn plan_and_bundle_views_render() {
        let mut app = app(&[]);
        key(&mut app, KeyCode::Char('3'));
        let s = screen(&mut app);
        assert!(s.contains("Members"), "{s}");
        assert!(s.contains("[ ]"), "{s}");
        key(&mut app, KeyCode::Char(' '));
        key(&mut app, KeyCode::Char('a'));
        let s = screen(&mut app);
        assert!(s.contains("install    a.lsp  (bundle cpp)"), "{s}");
        assert!(s.contains("Enter/y: apply 1 action(s)"), "{s}");
        key(&mut app, KeyCode::Esc);
        key(&mut app, KeyCode::Char('?'));
        let s = screen(&mut app);
        assert!(s.contains("Help"), "{s}");
    }
}
