//! Command line definition.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

use crate::config::{ColorChoice, Overrides};

#[derive(Debug, Parser)]
#[command(
    name = "codium-setup",
    version,
    about = "Manage VSCodium extensions with a curated catalog and bundles",
    long_about = "Manage VSCodium extensions with a curated catalog and bundles.\n\n\
                  Without a subcommand the interactive terminal UI is started."
)]
pub struct Cli {
    #[command(flatten)]
    pub global: GlobalArgs,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Args)]
pub struct GlobalArgs {
    /// Read this config file instead of $XDG_CONFIG_HOME/codium-setup/config.toml
    #[arg(long, global = true, value_name = "PATH")]
    pub config: Option<PathBuf>,
    /// Ignore the config file
    #[arg(long, global = true, conflicts_with = "config")]
    pub no_config: bool,
    /// Use this catalog file instead of the default one
    #[arg(long, global = true, value_name = "PATH")]
    pub catalog: Option<PathBuf>,
    /// Do not access the network
    #[arg(long, global = true, overrides_with = "online")]
    pub offline: bool,
    /// Allow network access (overrides `offline = true` in the config)
    #[arg(long, global = true, overrides_with = "offline")]
    pub online: bool,
    /// VSCodium command, e.g. "flatpak run com.vscodium.codium"
    #[arg(long, global = true, value_name = "CMD")]
    pub codium: Option<String>,
    /// Extensions directory passed to codium
    #[arg(long, global = true, value_name = "DIR")]
    pub extensions_dir: Option<PathBuf>,
    /// When to use colours
    #[arg(long, global = true, value_enum, value_name = "WHEN")]
    pub color: Option<ColorChoice>,
    /// Show more details (e.g. skipped actions)
    #[arg(short, long, global = true)]
    pub verbose: bool,
}

impl GlobalArgs {
    pub fn overrides(&self) -> Overrides {
        Overrides {
            config: self.config.clone(),
            no_config: self.no_config,
            catalog: self.catalog.clone(),
            offline: if self.offline {
                Some(true)
            } else if self.online {
                Some(false)
            } else {
                None
            },
            codium: self.codium.clone(),
            extensions_dir: self.extensions_dir.clone(),
            color: self.color,
        }
    }
}

#[derive(Debug, Args, Clone, Copy, Default)]
pub struct ConfirmArgs {
    /// Only show what would be done
    #[arg(short = 'n', long)]
    pub dry_run: bool,
    /// Do not ask for confirmation
    #[arg(short, long)]
    pub yes: bool,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Start the interactive terminal UI (default)
    Tui,
    /// List installed extensions (or catalog extensions with --available)
    List(ListArgs),
    /// Show details of an extension
    Show {
        /// Extension id (publisher.name)
        id: String,
    },
    /// Search Open VSX (network)
    Search {
        #[arg(required = true, value_name = "TERM")]
        query: Vec<String>,
        /// Maximum number of results
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Install extensions (catalog or arbitrary ids)
    Install {
        #[arg(required = true, value_name = "ID")]
        ids: Vec<String>,
        #[command(flatten)]
        confirm: ConfirmArgs,
    },
    /// Uninstall extensions
    Remove {
        #[arg(required = true, value_name = "ID")]
        ids: Vec<String>,
        #[command(flatten)]
        confirm: ConfirmArgs,
    },
    /// Replace deprecated extensions by their successors (default: all installed)
    Replace {
        #[arg(value_name = "ID")]
        ids: Vec<String>,
        #[command(flatten)]
        confirm: ConfirmArgs,
    },
    /// Work with bundles
    #[command(subcommand)]
    Bundle(BundleCommand),
    /// Update extensions (default: all installed)
    Update {
        #[arg(value_name = "ID")]
        ids: Vec<String>,
        #[command(flatten)]
        confirm: ConfirmArgs,
    },
    /// Print install commands for the native packages of the installed
    /// (or the given) extensions; run them with
    /// `eval "$(codium-setup system-packages)"`
    SystemPackages {
        #[arg(value_name = "ID")]
        ids: Vec<String>,
    },
    /// Inspect and validate the catalog
    #[command(subcommand)]
    Catalog(CatalogCommand),
    /// Inspect the configuration
    #[command(subcommand)]
    Config(ConfigCommand),
}

#[derive(Debug, Args)]
pub struct ListArgs {
    /// Only installed extensions that are not in the catalog
    #[arg(long, group = "selection")]
    pub unknown: bool,
    /// Only installed extensions that are deprecated
    #[arg(long, group = "selection")]
    pub deprecated: bool,
    /// Catalog extensions that are not installed
    #[arg(long, group = "selection")]
    pub available: bool,
    /// Installed extensions with a newer version on Open VSX (network)
    #[arg(long, group = "selection")]
    pub outdated: bool,
    /// Only extensions of this category
    #[arg(long, value_name = "KEY")]
    pub category: Option<String>,
    /// Only members of this bundle (including included bundles)
    #[arg(long, value_name = "KEY")]
    pub bundle: Option<String>,
    /// Machine-readable output
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Subcommand)]
pub enum BundleCommand {
    /// List bundles
    List,
    /// Show the members of a bundle
    Show { bundle: String },
    /// Install bundles: mandatory members, selected optional ones, removals
    Apply {
        #[arg(required = true, value_name = "BUNDLE")]
        bundles: Vec<String>,
        /// Also install all optional members
        #[arg(long, conflicts_with = "with")]
        with_optional: bool,
        /// Also install these optional members
        #[arg(long, value_name = "ID", value_delimiter = ',')]
        with: Vec<String>,
        #[command(flatten)]
        confirm: ConfirmArgs,
    },
}

#[derive(Debug, Subcommand)]
pub enum CatalogCommand {
    /// Validate the catalog
    Check {
        /// Also verify on Open VSX that every extension id exists (network)
        #[arg(long)]
        verify: bool,
    },
    /// Show which catalog is in effect and why
    Path,
    /// Print the embedded default catalog
    Default,
    /// Print installed extensions missing in the catalog as a TOML snippet
    Export {
        /// Export all installed extensions
        #[arg(long)]
        all: bool,
    },
    /// Print the JSON Schema of the catalog format
    Schema,
}

#[derive(Debug, Subcommand)]
pub enum ConfigCommand {
    /// Show the effective configuration and where each value comes from
    Show,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_bundle_apply() {
        let cli = Cli::try_parse_from([
            "codium-setup",
            "--offline",
            "bundle",
            "apply",
            "cpp",
            "yocto",
            "--with",
            "a.b,c.d",
            "-n",
        ])
        .unwrap();
        assert_eq!(cli.global.overrides().offline, Some(true));
        let Some(Command::Bundle(BundleCommand::Apply {
            bundles,
            with,
            confirm,
            ..
        })) = cli.command
        else {
            panic!()
        };
        assert_eq!(bundles, ["cpp", "yocto"]);
        assert_eq!(with, ["a.b", "c.d"]);
        assert!(confirm.dry_run);
    }
}
