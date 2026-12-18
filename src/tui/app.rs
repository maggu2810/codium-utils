//! TUI state and key handling, independent of the terminal (testable).

use indexmap::{IndexMap, IndexSet};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::widgets::TableState;

use crate::catalog::{Catalog, Membership, ResolvedBundles};
use crate::id::ExtensionId;
use crate::inventory::{self, Inventory, State};
use crate::marketplace::{self, ExtensionInfo};
use crate::plan::{Intent, OptionalSelection, Plan, Planner};
use crate::platform::Platform;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Installed,
    Catalog,
    Bundles,
}

impl View {
    pub const ALL: [View; 3] = [View::Installed, View::Catalog, View::Bundles];

    pub fn index(self) -> usize {
        match self {
            View::Installed => 0,
            View::Catalog => 1,
            View::Bundles => 2,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            View::Installed => "Installed",
            View::Catalog => "Catalog",
            View::Bundles => "Bundles",
        }
    }
}

/// A pane of the column navigation (Miller columns). Two adjacent columns
/// are visible at a time; `→`/`←` move the focus and slide the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    List,
    Bundles,
    Members,
    Details,
}

impl View {
    pub fn columns(self) -> &'static [Column] {
        match self {
            View::Bundles => &[Column::Bundles, Column::Members, Column::Details],
            View::Installed | View::Catalog => &[Column::List, Column::Details],
        }
    }
}

/// Window start and focused column for navigation position `nav`.
///
/// With columns `[A, B, C]` the positions are: `A* B`, `A B*`, `B* C`,
/// `B C*` — so after sliding, the list stays focused while the next column
/// is shown live, and one more step focuses that column.
pub fn nav_layout(nav: usize, columns: usize) -> (usize, usize) {
    let max = 2 * columns.saturating_sub(1) - 1;
    let nav = nav.min(max);
    (nav / 2, nav.div_ceil(2))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Install,
    Remove,
    Replace,
    Update,
}

impl Mark {
    pub fn marker(self) -> &'static str {
        match self {
            Mark::Install => "+",
            Mark::Remove => "-",
            Mark::Replace => "⇄",
            Mark::Update => "↻",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogKind {
    Running,
    Ok,
    Failed,
    Info,
}

#[derive(Debug, Clone)]
pub struct LogLine {
    pub kind: LogKind,
    pub text: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ApplyState {
    pub total: usize,
    pub log: Vec<LogLine>,
    pub done: bool,
    pub failed: usize,
    pub scroll: u16,
}

#[derive(Debug, Clone)]
pub enum Mode {
    Normal,
    Filter,
    Help,
    ConfirmQuit,
    Plan { plan: Plan, scroll: u16 },
    Applying(ApplyState),
    Search(SearchState),
}

/// Open VSX search popup.
#[derive(Debug, Clone, Default)]
pub struct SearchState {
    pub query: String,
    pub editing: bool,
    pub loading: bool,
    pub results: Vec<ExtensionInfo>,
    pub table: TableState,
    pub error: Option<String>,
}

/// State of the background Open VSX lookup for installed extensions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarketState {
    Offline,
    Loading,
    Ready,
    Failed(String),
}

/// Side effects requested by key handling, executed by the event loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    Apply(Plan),
    OpenUrl(String),
    /// Fetch Open VSX information for these extensions.
    FetchInfo(Vec<ExtensionId>),
    Search(String),
}

/// Messages from the worker thread that applies a plan.
#[derive(Debug, Clone)]
pub enum WorkerMsg {
    Started {
        label: String,
    },
    Finished {
        error: Option<String>,
    },
    Done {
        inventory: Result<Inventory, String>,
    },
    MarketInfo {
        infos: Vec<ExtensionInfo>,
        errors: Vec<String>,
    },
    SearchResults(Result<Vec<ExtensionInfo>, String>),
}

/// One extension as shown in any extension list (Installed, Catalog,
/// bundle members, search results).
#[derive(Debug, Clone)]
pub struct Item {
    pub id: ExtensionId,
    pub name: String,
    pub version: Option<String>,
    pub state: State,
    pub category: String,
    pub mark: Option<Mark>,
    pub replaced_by: Vec<ExtensionId>,
    /// Newer version on Open VSX, if known.
    pub latest: Option<String>,
    /// The catalog entry carries a warning.
    pub warned: bool,
}

pub struct App {
    pub catalog: Catalog,
    pub inventory: Inventory,
    pub platform: Platform,
    pub gallery_url: String,
    /// Shown in the header when a non-default catalog is used.
    pub catalog_label: Option<String>,
    pub view: View,
    pub filter: String,
    pub category: Option<String>,
    pub marks: IndexMap<ExtensionId, Mark>,
    /// Marked bundles with their selected optional members.
    pub bundle_marks: IndexMap<String, IndexSet<ExtensionId>>,
    pub update_all: bool,
    pub tables: [TableState; 3],
    pub members: TableState,
    /// Column navigation position per view (see [`nav_layout`]).
    pub nav: [usize; 3],
    /// Scroll offset of the details pane when it has the focus.
    pub detail_scroll: u16,
    pub mode: Mode,
    pub status: Option<String>,
    pub should_quit: bool,
    /// Open VSX metadata of installed extensions.
    pub market: IndexMap<ExtensionId, ExtensionInfo>,
    pub market_state: MarketState,
    /// Effects produced outside key handling (e.g. after applying).
    pub effects: Vec<Effect>,
}

impl App {
    pub fn new(
        catalog: Catalog,
        inventory: Inventory,
        platform: Platform,
        gallery_url: String,
    ) -> Self {
        let mut app = Self {
            catalog,
            inventory,
            platform,
            gallery_url,
            catalog_label: None,
            view: View::Installed,
            filter: String::new(),
            category: None,
            marks: IndexMap::new(),
            bundle_marks: IndexMap::new(),
            update_all: false,
            tables: Default::default(),
            members: TableState::default(),
            nav: [0; 3],
            detail_scroll: 0,
            mode: Mode::Normal,
            status: None,
            should_quit: false,
            market: IndexMap::new(),
            market_state: MarketState::Offline,
            effects: Vec::new(),
        };
        app.clamp();
        app
    }

    /// Enables Open VSX lookups and requests info for installed extensions.
    pub fn go_online(&mut self) {
        self.market_state = MarketState::Loading;
        let ids = self.inventory.iter().map(|(id, _)| id.clone()).collect();
        self.effects.push(Effect::FetchInfo(ids));
    }

    pub fn online(&self) -> bool {
        self.market_state != MarketState::Offline
    }

    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    /// Newer Open VSX version of an installed extension.
    pub fn latest_if_newer(&self, id: &ExtensionId) -> Option<&str> {
        let installed = self.inventory.version(id)?;
        let info = self.market.get(id)?;
        let pre = self.catalog.extension(id).is_some_and(|e| e.pre_release);
        let latest = info.latest(pre);
        marketplace::is_newer(latest, installed).then_some(latest)
    }

    pub fn outdated(&self) -> usize {
        self.inventory
            .iter()
            .filter(|(id, _)| self.latest_if_newer(id).is_some())
            .count()
    }

    // -----------------------------------------------------------------
    // Derived data
    // -----------------------------------------------------------------

    pub fn pending(&self) -> usize {
        self.marks.len() + self.bundle_marks.len() + usize::from(self.update_all)
    }

    pub fn deprecated_installed(&self) -> usize {
        inventory::deprecated_installed(&self.catalog, &self.inventory).len()
    }

    /// Rows of the Installed or Catalog view after filtering.
    pub fn items(&self) -> Vec<Item> {
        let rows = match self.view {
            View::Installed => inventory::installed_rows(&self.catalog, &self.inventory),
            View::Catalog => {
                let mut rows = inventory::catalog_rows(&self.catalog, &self.inventory);
                let order = |r: &inventory::Row<'_>| {
                    r.entry
                        .and_then(|e| self.catalog.categories.get_index_of(&e.category))
                        .unwrap_or(usize::MAX)
                };
                rows.sort_by(|a, b| order(a).cmp(&order(b)).then_with(|| a.id.cmp(&b.id)));
                rows
            }
            View::Bundles => Vec::new(),
        };
        let needle = self.filter.to_lowercase();
        rows.into_iter()
            .filter(|r| {
                self.category
                    .as_ref()
                    .is_none_or(|c| r.entry.is_some_and(|e| &e.category == c))
            })
            .filter(|r| {
                needle.is_empty()
                    || r.id.as_str().contains(&needle)
                    || r.entry.is_some_and(|e| {
                        e.display_name().to_lowercase().contains(&needle)
                            || e.tags.iter().any(|t| t.to_lowercase().contains(&needle))
                            || e.category.contains(&needle)
                    })
            })
            .map(|r| self.item(r))
            .collect()
    }

    /// Display data of one extension; shared by every extension list.
    pub fn item_for(&self, id: &ExtensionId) -> Item {
        self.item(inventory::row(&self.catalog, &self.inventory, id))
    }

    fn item(&self, r: inventory::Row<'_>) -> Item {
        Item {
            name: r.display_name().to_owned(),
            category: r.entry.map_or_else(String::new, |e| {
                self.catalog.category_name(&e.category).to_owned()
            }),
            replaced_by: r.entry.map(|e| e.replaced_by.clone()).unwrap_or_default(),
            latest: self.latest_if_newer(&r.id).map(str::to_owned),
            warned: r.entry.is_some_and(|e| e.warning.is_some()),
            mark: self.marks.get(&r.id).copied(),
            id: r.id,
            version: r.version,
            state: r.state,
        }
    }

    pub fn bundle_keys(&self) -> Vec<String> {
        let needle = self.filter.to_lowercase();
        self.catalog
            .bundles
            .values()
            .filter(|b| {
                needle.is_empty()
                    || b.key.contains(&needle)
                    || b.name.to_lowercase().contains(&needle)
            })
            .map(|b| b.key.clone())
            .collect()
    }

    pub fn selected_bundle(&self) -> Option<String> {
        let keys = self.bundle_keys();
        self.tables[2].selected().and_then(|i| keys.get(i).cloned())
    }

    pub fn resolved(&self, key: &str) -> Option<ResolvedBundles> {
        self.catalog.resolve_bundles(&[key]).ok()
    }

    pub fn selected_item(&self) -> Option<Item> {
        let items = self.items();
        self.tables[self.view.index()]
            .selected()
            .and_then(|i| items.into_iter().nth(i))
    }

    /// The two visible columns (left, right) of the current view.
    pub fn window(&self) -> (Column, Column) {
        let cols = self.view.columns();
        let (start, _) = nav_layout(self.nav[self.view.index()], cols.len());
        (cols[start], cols[start + 1])
    }

    /// The column that has the keyboard focus.
    pub fn focus(&self) -> Column {
        let cols = self.view.columns();
        cols[nav_layout(self.nav[self.view.index()], cols.len()).1]
    }

    /// The extension the detail pane and `i`/`d`/`r`/`u`/`o` refer to.
    pub fn selected_extension(&self) -> Option<ExtensionId> {
        match (self.view, self.focus()) {
            (View::Bundles, Column::Bundles) => None,
            (View::Bundles, _) => {
                let key = self.selected_bundle()?;
                let r = self.resolved(&key)?;
                let i = self.members.selected()?;
                r.members.get_index(i).map(|(id, _)| id.clone())
            }
            _ => self.selected_item().map(|i| i.id),
        }
    }

    fn member_count(&self) -> usize {
        self.selected_bundle()
            .and_then(|k| self.resolved(&k))
            .map_or(0, |r| r.members.len())
    }

    fn list_len(&self) -> usize {
        match self.focus() {
            Column::Members => self.member_count(),
            Column::Bundles => self.bundle_keys().len(),
            Column::List => self.items().len(),
            Column::Details => 0,
        }
    }

    /// Keeps all cursors inside their lists.
    pub fn clamp(&mut self) {
        fn fit(t: &mut TableState, len: usize) {
            t.select(match (len, t.selected()) {
                (0, _) => None,
                (n, Some(i)) => Some(i.min(n - 1)),
                (_, None) => Some(0),
            });
        }
        let saved = self.view;
        for view in View::ALL {
            self.view = view;
            let len = if view == View::Bundles {
                self.bundle_keys().len()
            } else {
                self.items().len()
            };
            fit(&mut self.tables[view.index()], len);
        }
        self.view = saved;
        let len = self.member_count();
        fit(&mut self.members, len);
    }

    fn nav_step(&mut self, forward: bool) {
        let max = 2 * (self.view.columns().len() - 1) - 1;
        let nav = &mut self.nav[self.view.index()];
        if forward && *nav < max {
            *nav += 1;
        } else if !forward && *nav > 0 {
            *nav -= 1;
        } else {
            return;
        }
        if self.focus() == Column::Details {
            self.detail_scroll = 0;
        }
    }

    // -----------------------------------------------------------------
    // Plan
    // -----------------------------------------------------------------

    pub fn build_plan(&self) -> Result<Plan, String> {
        let mut p = Planner::new(&self.catalog, &self.inventory);
        let by = |m: Mark| -> Vec<ExtensionId> {
            self.marks
                .iter()
                .filter(|(_, v)| **v == m)
                .map(|(id, _)| id.clone())
                .collect()
        };
        let mut intents = Vec::new();
        for (mark, make) in [
            (
                Mark::Remove,
                Intent::Remove as fn(Vec<ExtensionId>) -> Intent,
            ),
            (Mark::Replace, |ids| Intent::Replace(Some(ids))),
            (Mark::Install, Intent::Install),
        ] {
            let ids = by(mark);
            if !ids.is_empty() {
                intents.push(make(ids));
            }
        }
        for (key, optional) in &self.bundle_marks {
            intents.push(Intent::ApplyBundles {
                bundles: vec![key.clone()],
                optional: OptionalSelection::Selected(optional.iter().cloned().collect()),
            });
        }
        if self.update_all {
            intents.push(Intent::Update(None));
        } else {
            let ids = by(Mark::Update);
            if !ids.is_empty() {
                intents.push(Intent::Update(Some(ids)));
            }
        }
        for intent in intents {
            p.add(intent).map_err(|e| e.to_string())?;
        }
        Ok(p.finish())
    }

    pub fn clear_marks(&mut self) {
        self.marks.clear();
        self.bundle_marks.clear();
        self.update_all = false;
    }

    // -----------------------------------------------------------------
    // Events
    // -----------------------------------------------------------------

    pub fn on_worker(&mut self, msg: WorkerMsg) {
        let msg = match msg {
            WorkerMsg::MarketInfo { infos, errors } => {
                for info in infos {
                    if let Some(id) = info.extension_id() {
                        self.market.insert(id, info);
                    }
                }
                self.market_state = match errors.first() {
                    Some(e) if self.market.is_empty() => MarketState::Failed(e.clone()),
                    _ => MarketState::Ready,
                };
                return;
            }
            WorkerMsg::SearchResults(result) => {
                if let Mode::Search(s) = &mut self.mode {
                    s.loading = false;
                    match result {
                        Ok(results) => {
                            s.table.select((!results.is_empty()).then_some(0));
                            s.results = results;
                            s.error = None;
                        }
                        Err(e) => s.error = Some(e),
                    }
                }
                return;
            }
            other => other,
        };
        let Mode::Applying(state) = &mut self.mode else {
            return;
        };
        match msg {
            WorkerMsg::Started { label } => state.log.push(LogLine {
                kind: LogKind::Running,
                text: label,
                detail: None,
            }),
            WorkerMsg::Finished { error } => {
                if let Some(line) = state.log.last_mut() {
                    line.kind = if error.is_some() {
                        state.failed += 1;
                        LogKind::Failed
                    } else {
                        LogKind::Ok
                    };
                    line.detail = error;
                }
            }
            WorkerMsg::MarketInfo { .. } | WorkerMsg::SearchResults(_) => {}
            WorkerMsg::Done { inventory } => {
                state.done = true;
                let ok = state.log.iter().filter(|l| l.kind == LogKind::Ok).count();
                state.log.push(LogLine {
                    kind: if state.failed == 0 {
                        LogKind::Ok
                    } else {
                        LogKind::Failed
                    },
                    text: format!("Done: {ok} succeeded, {} failed.", state.failed),
                    detail: None,
                });
                match inventory {
                    Ok(inv) => {
                        let missing: Vec<ExtensionId> = inv
                            .iter()
                            .map(|(id, _)| id.clone())
                            .filter(|id| !self.market.contains_key(id))
                            .collect();
                        if self.online() && !missing.is_empty() {
                            self.effects.push(Effect::FetchInfo(missing));
                        }
                        self.inventory = inv;
                    }
                    Err(e) => state.log.push(LogLine {
                        kind: LogKind::Failed,
                        text: "Cannot re-read installed extensions".into(),
                        detail: Some(e),
                    }),
                }
                self.clear_marks();
                self.clamp();
            }
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) -> Option<Effect> {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            if !matches!(&self.mode, Mode::Applying(s) if !s.done) {
                self.should_quit = true;
            }
            return None;
        }
        match &mut self.mode {
            Mode::Normal => return self.on_key_normal(key),
            Mode::Filter => match key.code {
                KeyCode::Enter => self.mode = Mode::Normal,
                KeyCode::Esc => {
                    self.filter.clear();
                    self.mode = Mode::Normal;
                }
                KeyCode::Backspace => {
                    self.filter.pop();
                }
                KeyCode::Char(c) => self.filter.push(c),
                _ => {}
            },
            Mode::Help => self.mode = Mode::Normal,
            Mode::Search(_) => return self.on_key_search(key),
            Mode::ConfirmQuit => {
                if matches!(key.code, KeyCode::Char('y' | 'Y')) {
                    self.should_quit = true;
                } else {
                    self.mode = Mode::Normal;
                }
            }
            Mode::Plan { plan, scroll } => match key.code {
                KeyCode::Enter | KeyCode::Char('y' | 'Y') if !plan.is_empty() => {
                    let plan = plan.clone();
                    self.mode = Mode::Applying(ApplyState {
                        total: plan.actions.len(),
                        ..ApplyState::default()
                    });
                    return Some(Effect::Apply(plan));
                }
                KeyCode::Down | KeyCode::Char('j') => *scroll = scroll.saturating_add(1),
                KeyCode::Up | KeyCode::Char('k') => *scroll = scroll.saturating_sub(1),
                _ => self.mode = Mode::Normal,
            },
            Mode::Applying(state) => match key.code {
                KeyCode::Down | KeyCode::Char('j') => state.scroll = state.scroll.saturating_add(1),
                KeyCode::Up | KeyCode::Char('k') => state.scroll = state.scroll.saturating_sub(1),
                KeyCode::Enter | KeyCode::Esc | KeyCode::Char('q') if state.done => {
                    self.mode = Mode::Normal;
                }
                _ => {}
            },
        }
        self.clamp();
        None
    }

    fn on_key_normal(&mut self, key: KeyEvent) -> Option<Effect> {
        self.status = None;
        match key.code {
            KeyCode::Char('q') | KeyCode::Esc => {
                if key.code == KeyCode::Esc && !self.filter.is_empty() {
                    self.filter.clear();
                } else if key.code == KeyCode::Esc && self.nav[self.view.index()] > 0 {
                    self.nav_step(false);
                } else if self.pending() > 0 {
                    self.mode = Mode::ConfirmQuit;
                } else {
                    self.should_quit = true;
                }
            }
            KeyCode::Char('?') | KeyCode::F(1) => self.mode = Mode::Help,
            KeyCode::Char('1') => self.set_view(View::Installed),
            KeyCode::Char('2') => self.set_view(View::Catalog),
            KeyCode::Char('3') => self.set_view(View::Bundles),
            KeyCode::Tab => self.set_view(View::ALL[(self.view.index() + 1) % 3]),
            KeyCode::BackTab => self.set_view(View::ALL[(self.view.index() + 2) % 3]),
            KeyCode::Right | KeyCode::Char('l') => self.nav_step(true),
            KeyCode::Left | KeyCode::Char('h') => self.nav_step(false),
            KeyCode::Down | KeyCode::Char('j') => self.move_cursor(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_cursor(-1),
            KeyCode::PageDown => self.move_cursor(10),
            KeyCode::PageUp => self.move_cursor(-10),
            KeyCode::Home | KeyCode::Char('g') => self.move_cursor(isize::MIN),
            KeyCode::End | KeyCode::Char('G') => self.move_cursor(isize::MAX),
            KeyCode::Char('/') => self.mode = Mode::Filter,
            KeyCode::Char('c') => self.cycle_category(),
            KeyCode::Char(' ') | KeyCode::Enter if self.view == View::Bundles => {
                self.toggle_bundle()
            }
            KeyCode::Char(' ') => self.toggle_default(),
            KeyCode::Char('i') => self.mark_selected(Mark::Install),
            KeyCode::Char('d') => self.mark_selected(Mark::Remove),
            KeyCode::Char('r') => self.mark_selected(Mark::Replace),
            KeyCode::Char('u') => self.mark_selected(Mark::Update),
            KeyCode::Char('R') => self.mark_all_deprecated(),
            KeyCode::Char('U') => {
                self.update_all = !self.update_all;
                self.status = Some(if self.update_all {
                    "Marked: update all installed extensions".into()
                } else {
                    "Unmarked: update all".into()
                });
            }
            KeyCode::Char('x') => {
                self.clear_marks();
                self.status = Some("All marks cleared".into());
            }
            KeyCode::Char('a' | 'p') => {
                if self.pending() == 0 {
                    self.status =
                        Some("Nothing marked. Mark with i/d/r/u, bundles with Space.".into());
                } else {
                    match self.build_plan() {
                        Ok(plan) => self.mode = Mode::Plan { plan, scroll: 0 },
                        Err(e) => self.status = Some(format!("Cannot build plan: {e}")),
                    }
                }
            }
            KeyCode::Char('o') => {
                if let Some(id) = self.selected_extension() {
                    return Some(Effect::OpenUrl(id.open_vsx_url(&self.gallery_url)));
                }
            }
            KeyCode::Char('s') => {
                if self.online() {
                    self.mode = Mode::Search(SearchState {
                        editing: true,
                        ..SearchState::default()
                    });
                } else {
                    self.status = Some("Search needs network access (offline mode)".into());
                }
            }
            _ => {}
        }
        self.clamp();
        None
    }

    fn on_key_search(&mut self, key: KeyEvent) -> Option<Effect> {
        let Mode::Search(s) = &mut self.mode else {
            return None;
        };
        if s.editing {
            match key.code {
                KeyCode::Enter if !s.query.trim().is_empty() => {
                    s.editing = false;
                    s.loading = true;
                    s.error = None;
                    return Some(Effect::Search(s.query.trim().to_owned()));
                }
                KeyCode::Esc => self.mode = Mode::Normal,
                KeyCode::Backspace => {
                    s.query.pop();
                }
                KeyCode::Char(c) => s.query.push(c),
                _ => {}
            }
            return None;
        }
        let len = s.results.len();
        let selected = s
            .table
            .selected()
            .and_then(|i| s.results.get(i))
            .and_then(ExtensionInfo::extension_id);
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => self.mode = Mode::Normal,
            KeyCode::Char('/' | 's') => s.editing = true,
            KeyCode::Down | KeyCode::Char('j') if len > 0 => {
                s.table
                    .select(Some(s.table.selected().map_or(0, |i| (i + 1).min(len - 1))));
            }
            KeyCode::Up | KeyCode::Char('k') if len > 0 => {
                s.table
                    .select(Some(s.table.selected().map_or(0, |i| i.saturating_sub(1))));
            }
            KeyCode::Char('i' | ' ') | KeyCode::Enter => {
                if let Some(id) = selected {
                    if self.inventory.is_installed(&id) {
                        self.status = Some(format!("{id}: already installed"));
                    } else if self.marks.shift_remove(&id).is_some() {
                        self.status = Some(format!("Unmarked {id}"));
                    } else {
                        self.marks.insert(id.clone(), Mark::Install);
                        self.status = Some(format!("Marked {id}: Install"));
                    }
                }
            }
            KeyCode::Char('o') => {
                if let Some(id) = selected {
                    return Some(Effect::OpenUrl(id.open_vsx_url(&self.gallery_url)));
                }
            }
            _ => {}
        }
        None
    }

    fn set_view(&mut self, view: View) {
        self.view = view;
        self.detail_scroll = 0;
    }

    fn move_cursor(&mut self, delta: isize) {
        let focus = self.focus();
        if focus == Column::Details {
            let d = i32::try_from(delta.clamp(-1000, 1000)).unwrap_or(0);
            self.detail_scroll = match d {
                -1000 => 0,
                d => u16::try_from((i32::from(self.detail_scroll) + d).clamp(0, 1000)).unwrap_or(0),
            };
            return;
        }
        let len = self.list_len();
        if len == 0 {
            return;
        }
        let state = if focus == Column::Members {
            &mut self.members
        } else {
            &mut self.tables[self.view.index()]
        };
        let cur = state.selected().unwrap_or(0) as isize;
        let next = cur.saturating_add(delta).clamp(0, len as isize - 1);
        state.select(Some(next as usize));
        if next != cur {
            self.detail_scroll = 0;
            if focus == Column::Bundles {
                self.members.select(Some(0));
            }
        }
    }

    fn cycle_category(&mut self) {
        let keys: Vec<&String> = self.catalog.categories.keys().collect();
        self.category = match &self.category {
            None => keys.first().map(|k| (*k).clone()),
            Some(cur) => keys
                .iter()
                .position(|k| *k == cur)
                .and_then(|i| keys.get(i + 1))
                .map(|k| (*k).clone()),
        };
    }

    fn mark_selected(&mut self, mark: Mark) {
        let Some(id) = self.selected_extension() else {
            return;
        };
        let installed = self.inventory.is_installed(&id);
        let deprecated = self
            .catalog
            .extension(&id)
            .is_some_and(|e| e.is_deprecated());
        let invalid = match mark {
            Mark::Install if installed => Some("already installed"),
            Mark::Remove | Mark::Update if !installed => Some("not installed"),
            Mark::Replace if !deprecated => Some("not deprecated in the catalog"),
            Mark::Replace if !installed => Some("not installed"),
            _ => None,
        };
        if let Some(why) = invalid {
            self.status = Some(format!("{id}: {why}"));
            return;
        }
        if self.marks.get(&id) == Some(&mark) {
            self.marks.shift_remove(&id);
            self.status = Some(format!("Unmarked {id}"));
        } else {
            self.marks.insert(id.clone(), mark);
            self.status = Some(format!("Marked {id}: {mark:?}"));
        }
    }

    /// Space: unmark, or install (not installed) / replace (deprecated).
    fn toggle_default(&mut self) {
        let Some(id) = self.selected_extension() else {
            return;
        };
        if self.marks.shift_remove(&id).is_some() {
            self.status = Some(format!("Unmarked {id}"));
        } else if !self.inventory.is_installed(&id) {
            self.mark_selected(Mark::Install);
        } else if self
            .catalog
            .extension(&id)
            .is_some_and(|e| e.is_deprecated())
        {
            self.mark_selected(Mark::Replace);
        } else {
            self.status = Some(format!("{id} is installed; use d to remove or u to update"));
        }
    }

    fn mark_all_deprecated(&mut self) {
        let ids: Vec<ExtensionId> = inventory::deprecated_installed(&self.catalog, &self.inventory)
            .into_iter()
            .map(|e| e.id.clone())
            .collect();
        if ids.is_empty() {
            self.status = Some("No deprecated extensions installed".into());
            return;
        }
        for id in &ids {
            self.marks.insert(id.clone(), Mark::Replace);
        }
        self.status = Some(format!(
            "Marked {} deprecated extension(s) for replacement",
            ids.len()
        ));
    }

    fn toggle_bundle(&mut self) {
        let Some(key) = self.selected_bundle() else {
            return;
        };
        if self.focus() != Column::Bundles {
            let Some((id, membership)) = self.resolved(&key).and_then(|r| {
                self.members
                    .selected()
                    .and_then(|i| r.members.get_index(i).map(|(id, m)| (id.clone(), *m)))
            }) else {
                return;
            };
            if membership == Membership::Mandatory {
                self.status = Some(format!("{id} is mandatory in this bundle"));
                return;
            }
            let selection = self.bundle_marks.entry(key.clone()).or_default();
            if !selection.shift_remove(&id) {
                selection.insert(id.clone());
                self.status = Some(format!("Bundle {key}: optional {id} selected"));
            } else {
                self.status = Some(format!("Bundle {key}: optional {id} deselected"));
            }
        } else if self.bundle_marks.shift_remove(&key).is_some() {
            self.status = Some(format!("Unmarked bundle {key}"));
        } else {
            self.bundle_marks.insert(key.clone(), IndexSet::new());
            self.status = Some(format!(
                "Marked bundle {key}; press → to select optional members"
            ));
        }
    }
}

#[cfg(test)]
pub(crate) mod tests_support {
    use super::*;
    use crate::backend::InstalledExtension;
    use crate::catalog;

    const CATALOG: &str = r#"
        [categories.c]
        name = "C"
        [extensions."a.lsp"]
        category = "c"
        [extensions."a.dbg"]
        category = "c"
        [extensions."old.lsp"]
        category = "c"
        status = "deprecated"
        replaced_by = ["a.lsp"]
        [bundles.cpp]
        name = "C++"
        extensions = ["a.lsp"]
        optional = ["a.dbg"]
    "#;

    pub fn app(installed: &[&str]) -> App {
        let cat = catalog::load_str(CATALOG, "test").unwrap().catalog;
        let inv = Inventory::new(
            installed
                .iter()
                .map(|i| InstalledExtension {
                    id: ExtensionId::parse(i).unwrap(),
                    version: "1.0".into(),
                })
                .collect(),
        );
        App::new(
            cat,
            inv,
            Platform {
                os: "linux".into(),
                distro_ids: vec!["fedora".into()],
            },
            "https://open-vsx.org".into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::tests_support::app;
    use super::*;

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::NONE)
    }

    #[test]
    fn replace_all_then_apply() {
        let mut app = app(&["old.lsp", "x.unknown"]);
        assert_eq!(app.deprecated_installed(), 1);
        app.on_key(key(KeyCode::Char('R')));
        assert_eq!(app.pending(), 1);
        assert!(app.on_key(key(KeyCode::Char('a'))).is_none());
        let Mode::Plan { plan, .. } = &app.mode else {
            panic!("{:?}", app.mode)
        };
        assert_eq!(plan.actions.len(), 2);
        let effect = app.on_key(key(KeyCode::Enter));
        assert!(matches!(effect, Some(Effect::Apply(_))));
        assert!(matches!(app.mode, Mode::Applying(_)));

        app.on_worker(WorkerMsg::Started { label: "x".into() });
        app.on_worker(WorkerMsg::Finished { error: None });
        app.on_worker(WorkerMsg::Done {
            inventory: Ok(Inventory::default()),
        });
        assert_eq!(app.pending(), 0);
        app.on_key(key(KeyCode::Enter));
        assert!(matches!(app.mode, Mode::Normal));
    }

    #[test]
    fn marks_are_validated_and_toggle() {
        let mut app = app(&["a.lsp"]);
        // Installed view, first row = a.lsp (installed).
        app.on_key(key(KeyCode::Char('i')));
        assert_eq!(app.pending(), 0);
        assert!(
            app.status
                .as_deref()
                .unwrap_or("")
                .contains("already installed")
        );
        app.on_key(key(KeyCode::Char('d')));
        assert_eq!(app.pending(), 1);
        app.on_key(key(KeyCode::Char('d')));
        assert_eq!(app.pending(), 0);
    }

    #[test]
    fn filter_and_catalog_view() {
        let mut app = app(&[]);
        app.on_key(key(KeyCode::Char('2')));
        assert_eq!(app.items().len(), 3);
        app.on_key(key(KeyCode::Char('/')));
        for c in "dbg".chars() {
            app.on_key(key(KeyCode::Char(c)));
        }
        app.on_key(key(KeyCode::Enter));
        let items = app.items();
        assert_eq!(items.len(), 1);
        app.on_key(key(KeyCode::Char(' ')));
        assert_eq!(app.marks.get(&items[0].id), Some(&Mark::Install));
    }

    #[test]
    fn bundle_with_optional_member() {
        let mut app = app(&[]);
        app.on_key(key(KeyCode::Char('3')));
        app.on_key(key(KeyCode::Char(' ')));
        assert!(app.bundle_marks.contains_key("cpp"));
        app.on_key(key(KeyCode::Right));
        app.on_key(key(KeyCode::Char(' '))); // mandatory a.lsp → refused
        assert!(app.status.as_deref().unwrap_or("").contains("mandatory"));
        app.on_key(key(KeyCode::Down));
        app.on_key(key(KeyCode::Char(' '))); // optional a.dbg
        let plan = app.build_plan().unwrap();
        assert_eq!(plan.actions.len(), 2);
    }

    fn info(id: &str, version: &str) -> ExtensionInfo {
        ExtensionInfo {
            id: id.into(),
            version: version.into(),
            pre_release_version: None,
            incompatible: None,
            display_name: None,
            description: None,
            deprecated: false,
        }
    }

    #[test]
    fn market_info_marks_outdated_and_refetches_after_apply() {
        let mut app = app(&["a.lsp", "x.unknown"]);
        app.go_online();
        assert!(
            matches!(app.take_effects().as_slice(), [Effect::FetchInfo(ids)] if ids.len() == 2)
        );
        app.on_worker(WorkerMsg::MarketInfo {
            infos: vec![info("a.lsp", "2.0"), info("x.unknown", "1.0")],
            errors: vec![],
        });
        assert_eq!(app.market_state, MarketState::Ready);
        assert_eq!(app.outdated(), 1);
        assert_eq!(app.items()[0].latest.as_deref(), Some("2.0"));

        app.mode = Mode::Applying(ApplyState::default());
        let inv = Inventory::new(vec![crate::backend::InstalledExtension {
            id: ExtensionId::parse("a.new").unwrap(),
            version: "1".into(),
        }]);
        app.on_worker(WorkerMsg::Done { inventory: Ok(inv) });
        assert!(
            matches!(app.take_effects().as_slice(), [Effect::FetchInfo(ids)] if ids.len() == 1)
        );
    }

    #[test]
    fn search_marks_install() {
        let mut app = app(&[]);
        app.on_key(key(KeyCode::Char('s')));
        assert!(app.status.as_deref().unwrap_or("").contains("offline"));
        app.go_online();
        app.on_key(key(KeyCode::Char('s')));
        for c in "lint".chars() {
            app.on_key(key(KeyCode::Char(c)));
        }
        assert_eq!(
            app.on_key(key(KeyCode::Enter)),
            Some(Effect::Search("lint".into()))
        );
        app.on_worker(WorkerMsg::SearchResults(Ok(vec![
            info("z.lint", "1.0"),
            info("y.lint", "1.0"),
        ])));
        app.on_key(key(KeyCode::Down));
        app.on_key(key(KeyCode::Char('i')));
        assert_eq!(
            app.marks.get(&ExtensionId::parse("y.lint").unwrap()),
            Some(&Mark::Install)
        );
        app.on_key(key(KeyCode::Esc));
        assert!(matches!(app.mode, Mode::Normal));
        assert_eq!(app.pending(), 1);
    }

    #[test]
    fn column_navigation_in_bundles_view() {
        assert_eq!(nav_layout(0, 3), (0, 0));
        assert_eq!(nav_layout(1, 3), (0, 1));
        assert_eq!(nav_layout(2, 3), (1, 1));
        assert_eq!(nav_layout(3, 3), (1, 2));
        assert_eq!(nav_layout(9, 2), (0, 1));

        let mut app = app(&[]);
        app.on_key(key(KeyCode::Char('3')));
        assert_eq!(app.window(), (Column::Bundles, Column::Members));
        assert_eq!(app.focus(), Column::Bundles);
        app.on_key(key(KeyCode::Right));
        assert_eq!(app.focus(), Column::Members);
        app.on_key(key(KeyCode::Right));
        assert_eq!(app.window(), (Column::Members, Column::Details));
        assert_eq!(app.focus(), Column::Members);
        app.on_key(key(KeyCode::Down));
        assert_eq!(
            app.selected_extension().map(|i| i.to_string()).as_deref(),
            Some("a.dbg")
        );
        app.on_key(key(KeyCode::Right));
        assert_eq!(app.focus(), Column::Details);
        app.on_key(key(KeyCode::Down));
        assert_eq!(app.detail_scroll, 1);
        // Marking still refers to the shown extension.
        app.on_key(key(KeyCode::Char('i')));
        assert_eq!(app.marks.len(), 1);
        app.on_key(key(KeyCode::Right));
        assert_eq!(app.focus(), Column::Details);
        for _ in 0..3 {
            app.on_key(key(KeyCode::Left));
        }
        assert_eq!(app.focus(), Column::Bundles);
        // Esc steps back before quitting.
        app.on_key(key(KeyCode::Right));
        app.on_key(key(KeyCode::Esc));
        assert_eq!(app.focus(), Column::Bundles);
        assert!(!app.should_quit);
    }

    #[test]
    fn details_focus_in_list_views() {
        let mut app = app(&["a.lsp"]);
        assert_eq!(app.window(), (Column::List, Column::Details));
        app.on_key(key(KeyCode::Right));
        assert_eq!(app.focus(), Column::Details);
        app.on_key(key(KeyCode::Char('d')));
        assert_eq!(app.pending(), 1);
        app.on_key(key(KeyCode::Left));
        assert_eq!(app.focus(), Column::List);
    }

    #[test]
    fn quit_asks_when_marks_pending() {
        let mut app = app(&["a.lsp"]);
        app.on_key(key(KeyCode::Char('U')));
        app.on_key(key(KeyCode::Char('q')));
        assert!(matches!(app.mode, Mode::ConfirmQuit));
        assert!(!app.should_quit);
        app.on_key(key(KeyCode::Char('y')));
        assert!(app.should_quit);
    }
}
