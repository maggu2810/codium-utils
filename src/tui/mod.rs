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

    let mut terminal = ratatui::try_init()?;
    let result = event_loop(&mut terminal, &mut app, &backend);
    ratatui::restore();
    result.map(|()| ExitCode::SUCCESS)
}

fn event_loop(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    backend: &Arc<dyn ExtensionManager>,
) -> Result<()> {
    let (tx, rx): (Sender<WorkerMsg>, Receiver<WorkerMsg>) = mpsc::channel();
    while !app.should_quit {
        terminal.draw(|f| ui::render(f, app))?;
        while let Ok(msg) = rx.try_recv() {
            app.on_worker(msg);
        }
        if !event::poll(Duration::from_millis(100))? {
            continue;
        }
        if let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            match app.on_key(key) {
                Some(Effect::Apply(plan)) => spawn_apply(plan, Arc::clone(backend), tx.clone()),
                Some(Effect::OpenUrl(url)) => {
                    app.status = Some(match open_url(&url) {
                        Ok(()) => format!("Opened {url}"),
                        Err(e) => format!("Cannot open {url}: {e}"),
                    });
                }
                None => {}
            }
        }
    }
    Ok(())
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
