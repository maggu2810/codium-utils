use std::process::ExitCode;

use clap::Parser;

use codium_setup::cli::{Cli, Command};
use codium_setup::commands::{self, Context};
use codium_setup::config::Settings;

fn main() -> ExitCode {
    exit_quietly_on_broken_pipe();
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(err) => {
            eprintln!("error: {err:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> anyhow::Result<ExitCode> {
    let settings = Settings::load(&cli.global.overrides())?;
    let ctx = Context::new(settings, cli.global.verbose);
    match &cli.command {
        None | Some(Command::Tui) => codium_setup::tui::run(&ctx),
        Some(Command::List(args)) => commands::list(&ctx, args),
        Some(Command::Show { id }) => commands::show(&ctx, id),
        Some(Command::Search { query, limit }) => commands::search(&ctx, &query.join(" "), *limit),
        Some(Command::Install { ids, confirm }) => commands::install(&ctx, ids, *confirm),
        Some(Command::Remove { ids, confirm }) => commands::remove(&ctx, ids, *confirm),
        Some(Command::Replace { ids, confirm }) => commands::replace(&ctx, ids, *confirm),
        Some(Command::Update { ids, confirm }) => commands::update(&ctx, ids, *confirm),
        Some(Command::Bundle(cmd)) => commands::bundle(&ctx, cmd),
        Some(Command::SystemPackages { ids }) => commands::system_packages(&ctx, ids),
        Some(Command::Catalog(cmd)) => commands::catalog_cmd(&ctx, cmd),
        Some(Command::Config(cmd)) => commands::config_cmd(&ctx, cmd),
    }
}

/// `codium-setup list | head` closes stdout early; `println!` then panics
/// with "Broken pipe". Exit silently instead, like other CLI tools.
fn exit_quietly_on_broken_pipe() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = info
            .payload()
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| info.payload().downcast_ref::<&str>().copied())
            .unwrap_or_default();
        if msg.contains("Broken pipe") {
            std::process::exit(0);
        }
        default_hook(info);
    }));
}
