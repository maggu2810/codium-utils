//! Access to the installed extensions. All calls to `codium` go through the
//! [`ExtensionManager`] trait so that tests can use [`FakeBackend`].

mod codium;
mod fake;

pub use codium::CodiumCli;
pub use fake::{FakeBackend, FakeCall};

use thiserror::Error;

use crate::id::ExtensionId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledExtension {
    pub id: ExtensionId,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallRequest {
    pub id: ExtensionId,
    /// Specific version (`id@version`); latest if `None`.
    pub version: Option<String>,
    pub pre_release: bool,
    /// Reinstall / update to the latest version (`--force`).
    pub force: bool,
}

impl InstallRequest {
    pub fn latest(id: ExtensionId) -> Self {
        Self {
            id,
            version: None,
            pre_release: false,
            force: false,
        }
    }
}

#[derive(Debug, Error)]
pub enum BackendError {
    #[error("cannot run `{program}`: {source}")]
    Spawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
    #[error("`{command}` failed ({status}){}{}", fmt_output(.output), fmt_hint(.hint))]
    Failed {
        command: String,
        status: String,
        output: String,
        hint: Option<String>,
    },
    #[error("no codium command configured")]
    NoCommand,
}

fn fmt_output(o: &str) -> String {
    if o.trim().is_empty() {
        String::new()
    } else {
        format!(":\n{}", o.trim_end())
    }
}

fn fmt_hint(h: &Option<String>) -> String {
    h.as_ref()
        .map(|h| format!("\nhint: {h}"))
        .unwrap_or_default()
}

pub trait ExtensionManager: Send + Sync {
    fn list_installed(&self) -> Result<Vec<InstalledExtension>, BackendError>;
    fn install(&self, request: &InstallRequest) -> Result<(), BackendError>;
    fn uninstall(&self, id: &ExtensionId) -> Result<(), BackendError>;
    fn update_all(&self) -> Result<(), BackendError>;
}
