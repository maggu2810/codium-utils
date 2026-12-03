//! Configuration file and option precedence (ADR 0007):
//! command line > `config.toml` > built-in default.

use std::fmt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

pub const APP_DIR: &str = "codium-setup";
pub const DEFAULT_GALLERY_URL: &str = "https://open-vsx.org";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum ColorChoice {
    #[default]
    Auto,
    Always,
    Never,
}

/// `codium = "flatpak run x"` or `codium = ["flatpak", "run", "x"]`.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum CommandSpec {
    Line(String),
    Args(Vec<String>),
}

/// Contents of `config.toml`.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileConfig {
    catalog: Option<String>,
    offline: Option<bool>,
    codium: Option<CommandSpec>,
    extensions_dir: Option<String>,
    color: Option<ColorChoice>,
    gallery_url: Option<String>,
}

/// Options given on the command line (all optional).
#[derive(Debug, Default, Clone)]
pub struct Overrides {
    pub config: Option<PathBuf>,
    pub no_config: bool,
    pub catalog: Option<PathBuf>,
    pub offline: Option<bool>,
    pub codium: Option<String>,
    pub extensions_dir: Option<PathBuf>,
    pub color: Option<ColorChoice>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Origin {
    Default,
    ConfigFile,
    CommandLine,
    /// Found at its well-known location.
    Detected,
}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Origin::Default => "default",
            Origin::ConfigFile => "config file",
            Origin::CommandLine => "command line",
            Origin::Detected => "found in config directory",
        })
    }
}

#[derive(Debug, Clone)]
pub struct Sourced<T> {
    pub value: T,
    pub origin: Origin,
}

impl<T> Sourced<T> {
    fn new(value: T, origin: Origin) -> Self {
        Self { value, origin }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogChoice {
    Embedded,
    File(PathBuf),
}

impl fmt::Display for CatalogChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CatalogChoice::Embedded => f.write_str("<embedded default catalog>"),
            CatalogChoice::File(p) => write!(f, "{}", p.display()),
        }
    }
}

/// Effective settings after applying precedence.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The config file that was read, if any.
    pub config_file: Option<PathBuf>,
    pub catalog: Sourced<CatalogChoice>,
    pub offline: Sourced<bool>,
    pub codium: Sourced<Vec<String>>,
    pub extensions_dir: Sourced<Option<PathBuf>>,
    pub color: Sourced<ColorChoice>,
    pub gallery_url: Sourced<String>,
}

/// `$XDG_CONFIG_HOME/codium-setup` (or the platform equivalent).
pub fn config_dir() -> Option<PathBuf> {
    use etcetera::BaseStrategy;
    etcetera::choose_base_strategy()
        .ok()
        .map(|s| s.config_dir().join(APP_DIR))
}

impl Settings {
    pub fn load(o: &Overrides) -> Result<Self> {
        Self::load_with_dir(o, config_dir().as_deref())
    }

    /// `dir` is the directory holding `config.toml` and `catalog.toml`.
    pub fn load_with_dir(o: &Overrides, dir: Option<&Path>) -> Result<Self> {
        let (config_file, file) = if o.no_config {
            (None, FileConfig::default())
        } else if let Some(path) = &o.config {
            (Some(path.clone()), read_config(path)?)
        } else {
            match dir.map(|d| d.join("config.toml")) {
                Some(path) if path.is_file() => (Some(path.clone()), read_config(&path)?),
                _ => (None, FileConfig::default()),
            }
        };
        let base = config_file
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        let file_path = |s: &str| expand_path(s, base.as_deref());

        let catalog = if let Some(p) = &o.catalog {
            Sourced::new(CatalogChoice::File(p.clone()), Origin::CommandLine)
        } else if let Some(s) = &file.catalog {
            Sourced::new(CatalogChoice::File(file_path(s)?), Origin::ConfigFile)
        } else {
            match dir.map(|d| d.join("catalog.toml")) {
                Some(p) if p.is_file() => Sourced::new(CatalogChoice::File(p), Origin::Detected),
                _ => Sourced::new(CatalogChoice::Embedded, Origin::Default),
            }
        };

        let codium = if let Some(line) = &o.codium {
            Sourced::new(split_command(line)?, Origin::CommandLine)
        } else {
            match file.codium {
                Some(CommandSpec::Line(line)) => {
                    Sourced::new(split_command(&line)?, Origin::ConfigFile)
                }
                Some(CommandSpec::Args(args)) if !args.is_empty() => {
                    Sourced::new(args, Origin::ConfigFile)
                }
                Some(CommandSpec::Args(_)) => bail!("config: `codium` must not be empty"),
                None => Sourced::new(vec!["codium".to_owned()], Origin::Default),
            }
        };

        let extensions_dir = if let Some(p) = &o.extensions_dir {
            Sourced::new(Some(p.clone()), Origin::CommandLine)
        } else if let Some(s) = &file.extensions_dir {
            Sourced::new(Some(file_path(s)?), Origin::ConfigFile)
        } else {
            Sourced::new(None, Origin::Default)
        };

        Ok(Self {
            config_file,
            catalog,
            offline: pick(o.offline, file.offline, false),
            codium,
            extensions_dir,
            color: pick(o.color, file.color, ColorChoice::Auto),
            gallery_url: pick(None, file.gallery_url, DEFAULT_GALLERY_URL.to_owned()),
        })
    }
}

fn pick<T>(cli: Option<T>, file: Option<T>, default: T) -> Sourced<T> {
    match (cli, file) {
        (Some(v), _) => Sourced::new(v, Origin::CommandLine),
        (None, Some(v)) => Sourced::new(v, Origin::ConfigFile),
        (None, None) => Sourced::new(default, Origin::Default),
    }
}

fn read_config(path: &Path) -> Result<FileConfig> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("cannot read config file {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("invalid config file {}", path.display()))
}

fn split_command(line: &str) -> Result<Vec<String>> {
    match shlex::split(line) {
        Some(args) if !args.is_empty() => Ok(args),
        _ => bail!("invalid codium command `{line}`"),
    }
}

/// Expands `~` and `$VAR`; relative paths are resolved against `base`.
fn expand_path(s: &str, base: Option<&Path>) -> Result<PathBuf> {
    let expanded = shellexpand::full(s).with_context(|| format!("cannot expand path `{s}`"))?;
    let path = PathBuf::from(expanded.as_ref());
    Ok(match base {
        Some(base) if path.is_relative() => base.join(path),
        _ => path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, text: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, text).unwrap();
        p
    }

    #[test]
    fn defaults_without_files() {
        let dir = tempfile::tempdir().unwrap();
        let s = Settings::load_with_dir(&Overrides::default(), Some(dir.path())).unwrap();
        assert_eq!(s.catalog.value, CatalogChoice::Embedded);
        assert_eq!(s.codium.value, vec!["codium"]);
        assert!(!s.offline.value);
        assert_eq!(s.offline.origin, Origin::Default);
        assert!(s.config_file.is_none());
    }

    #[test]
    fn detected_catalog_and_config_file() {
        let dir = tempfile::tempdir().unwrap();
        let cat = write(dir.path(), "catalog.toml", "");
        let s = Settings::load_with_dir(&Overrides::default(), Some(dir.path())).unwrap();
        assert_eq!(s.catalog.value, CatalogChoice::File(cat));
        assert_eq!(s.catalog.origin, Origin::Detected);

        write(
            dir.path(),
            "config.toml",
            "catalog = \"mine.toml\"\noffline = true\ncodium = \"flatpak run com.vscodium.codium\"\n",
        );
        let s = Settings::load_with_dir(&Overrides::default(), Some(dir.path())).unwrap();
        assert_eq!(
            s.catalog.value,
            CatalogChoice::File(dir.path().join("mine.toml"))
        );
        assert_eq!(s.catalog.origin, Origin::ConfigFile);
        assert!(s.offline.value);
        assert_eq!(
            s.codium.value,
            vec!["flatpak", "run", "com.vscodium.codium"]
        );
    }

    #[test]
    fn command_line_wins() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            "config.toml",
            "offline = true\ncodium = [\"a\", \"b\"]\n",
        );
        let o = Overrides {
            offline: Some(false),
            catalog: Some("/x.toml".into()),
            codium: Some("codium-insiders".into()),
            ..Overrides::default()
        };
        let s = Settings::load_with_dir(&o, Some(dir.path())).unwrap();
        assert!(!s.offline.value);
        assert_eq!(s.offline.origin, Origin::CommandLine);
        assert_eq!(s.catalog.value, CatalogChoice::File("/x.toml".into()));
        assert_eq!(s.codium.value, vec!["codium-insiders"]);
        let s = Settings::load_with_dir(
            &Overrides {
                no_config: true,
                ..Overrides::default()
            },
            Some(dir.path()),
        )
        .unwrap();
        assert!(!s.offline.value);
    }

    #[test]
    fn unknown_keys_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "config.toml", "ofline = true\n");
        let err = Settings::load_with_dir(&Overrides::default(), Some(dir.path())).unwrap_err();
        assert!(format!("{err:#}").contains("unknown field"), "{err:#}");
    }
}
