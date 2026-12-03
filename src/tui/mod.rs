//! Interactive terminal UI (ratatui + crossterm), see docs/user-interface.md.

mod app;
mod ui;

use std::process::{Command, ExitCode, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;

use anyhow::Result;
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEventKind};

pub use app::{App, Effect, WorkerMsg};

use crate::marketplace::OpenVsx;

use crate::apply::{self, Event as ApplyEvent};
use crate::backend::ExtensionManager;
use crate::commands::Context;
use crate::config::CatalogChoice;
use crate::inventory::Inventory;
use crate::plan::Plan;

pub fn run(ctx: &Context) -> Result<ExitCode> {
    let catalog = ctx.catalog()?;
    let backend: Arc<dyn ExtensionManager> = Arc::new(ctx.backend());
    eprintln!("Reading installed extensions…");
    let inventory = ctx.inventory(backend.as_ref())?;

    let mut app = App::new(
        catalog,
        inventory,
        ctx.platform.clone(),
        ctx.settings.gallery_url.value.clone(),
    );
    if let CatalogChoice::File(p) = &ctx.settings.catalog.value {
        app.catalog_label = Some(p.file_name().map_or_else(
            || p.display().to_string(),
            |f| f.to_string_lossy().into_owned(),
        ));
    }

    let market = ctx.market().map(Arc::new);
    if market.is_some() {
        app.go_online();
    }

    let mut terminal = ratatui::try_init()?;
    let result = event_loop(&mut terminal, &mut app, &backend, market.as_ref());
    ratatui::restore();
    result.map(|()| ExitCode::SUCCESS)
}

fn event_loop(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    backend: &Arc<dyn ExtensionManager>,
    market: Option<&Arc<OpenVsx>>,
) -> Result<()> {
    let (tx, rx): (Sender<WorkerMsg>, Receiver<WorkerMsg>) = mpsc::channel();
    while !app.should_quit {
        for effect in app.take_effects() {
            run_effect(effect, app, backend, market, &tx);
        }
        terminal.draw(|f| ui::render(f, app))?;
        while let Ok(msg) = rx.try_recv() {
            app.on_worker(msg);
        }
        if !event::poll(Duration::from_millis(100))? {
            continue;
        }
        if let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
            && let Some(effect) = app.on_key(key)
        {
            run_effect(effect, app, backend, market, &tx);
        }
    }
    if let Some(m) = market {
        m.save_cache();
    }
    Ok(())
}

fn run_effect(
    effect: Effect,
    app: &mut App,
    backend: &Arc<dyn ExtensionManager>,
    market: Option<&Arc<OpenVsx>>,
    tx: &Sender<WorkerMsg>,
) {
    match effect {
        Effect::Apply(plan) => spawn_apply(plan, Arc::clone(backend), tx.clone()),
        Effect::OpenUrl(url) => {
            app.status = Some(match open_url(&url) {
                Ok(()) => format!("Opened {url}"),
                Err(e) => format!("Cannot open {url}: {e}"),
            });
        }
        Effect::FetchInfo(ids) => {
            if let Some(market) = market {
                let (market, tx) = (Arc::clone(market), tx.clone());
                std::thread::spawn(move || {
                    let mut infos = Vec::new();
                    let mut errors = Vec::new();
                    for (_, result) in market.info_many(&ids) {
                        match result {
                            Ok(Some(info)) => infos.push(info),
                            Ok(None) => {}
                            Err(e) => errors.push(e),
                        }
                    }
                    let _ = tx.send(WorkerMsg::MarketInfo { infos, errors });
                });
            }
        }
        Effect::Search(query) => {
            if let Some(market) = market {
                let (market, tx) = (Arc::clone(market), tx.clone());
                std::thread::spawn(move || {
                    let result = market.search(&query, 30).map_err(|e| e.to_string());
                    let _ = tx.send(WorkerMsg::SearchResults(result));
                });
            }
        }
    }
}

/// Applies the plan on a worker thread and reports progress via `tx`.
fn spawn_apply(plan: Plan, backend: Arc<dyn ExtensionManager>, tx: Sender<WorkerMsg>) {
    std::thread::spawn(move || {
        apply::apply(&plan, backend.as_ref(), |event| {
            let msg = match event {
                ApplyEvent::Started { action, .. } => WorkerMsg::Started {
                    label: action.to_string(),
                },
                ApplyEvent::Finished { result, .. } => WorkerMsg::Finished {
                    error: result.as_ref().err().map(ToString::to_string),
                },
            };
            let _ = tx.send(msg);
        });
        let inventory = backend
            .list_installed()
            .map(Inventory::new)
            .map_err(|e| e.to_string());
        let _ = tx.send(WorkerMsg::Done { inventory });
    });
}

fn open_url(url: &str) -> std::io::Result<()> {
    let (program, args): (&str, Vec<&str>) = if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else if cfg!(windows) {
        ("cmd", vec!["/C", "start", "", url])
    } else {
        ("xdg-open", vec![url])
    };
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
}
