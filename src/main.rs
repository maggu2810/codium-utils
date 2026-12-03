use std::process::ExitCode;

use clap::Parser;

use codium_setup::cli::{Cli, Command};
use codium_setup::commands::{self, Context};
use codium_setup::config::Settings;

fn main() -> ExitCode {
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
        None | Some(Command::Tui) => {
            eprintln!("The terminal UI is not implemented yet; see `codium-setup --help`.");
            Ok(ExitCode::from(2))
        }
        Some(Command::List(args)) => commands::list(&ctx, args),
        Some(Command::Show { id }) => commands::show(&ctx, id),
        Some(Command::Install { ids, confirm }) => commands::install(&ctx, ids, *confirm),
        Some(Command::Remove { ids, confirm }) => commands::remove(&ctx, ids, *confirm),
        Some(Command::Replace { ids, confirm }) => commands::replace(&ctx, ids, *confirm),
        Some(Command::Update { ids, confirm }) => commands::update(&ctx, ids, *confirm),
        Some(Command::Bundle(cmd)) => commands::bundle(&ctx, cmd),
        Some(Command::Catalog(cmd)) => commands::catalog_cmd(&ctx, cmd),
        Some(Command::Config(cmd)) => commands::config_cmd(&ctx, cmd),
    }
}
