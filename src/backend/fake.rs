use std::collections::BTreeSet;
use std::sync::Mutex;

use indexmap::IndexMap;

use super::{BackendError, ExtensionManager, InstallRequest, InstalledExtension};
use crate::id::ExtensionId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FakeCall {
    Install(InstallRequest),
    Uninstall(ExtensionId),
    UpdateAll,
}

/// In-memory backend for tests and `--fake` demos.
#[derive(Debug, Default)]
pub struct FakeBackend {
    state: Mutex<FakeState>,
}

#[derive(Debug, Default)]
struct FakeState {
    installed: IndexMap<ExtensionId, String>,
    calls: Vec<FakeCall>,
    failing: BTreeSet<ExtensionId>,
}

impl FakeBackend {
    pub fn with_installed<'a>(items: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let fake = Self::default();
        if let Ok(mut s) = fake.state.lock() {
            for (id, version) in items {
                if let Ok(id) = ExtensionId::parse(id) {
                    s.installed.insert(id, version.to_owned());
                }
            }
        }
        fake
    }

    /// Makes every operation on `id` fail.
    pub fn fail_on(&self, id: &str) {
        if let (Ok(mut s), Ok(id)) = (self.state.lock(), ExtensionId::parse(id)) {
            s.failing.insert(id);
        }
    }

    pub fn calls(&self) -> Vec<FakeCall> {
        self.state
            .lock()
            .map(|s| s.calls.clone())
            .unwrap_or_default()
    }

    fn with<T>(
        &self,
        f: impl FnOnce(&mut FakeState) -> Result<T, BackendError>,
    ) -> Result<T, BackendError> {
        let mut guard = self.state.lock().map_err(|_| BackendError::NoCommand)?;
        f(&mut guard)
    }
}

fn failure(id: &ExtensionId) -> BackendError {
    BackendError::Failed {
        command: format!("fake {id}"),
        status: "exit status: 1".into(),
        output: "simulated failure".into(),
        hint: None,
    }
}

impl ExtensionManager for FakeBackend {
    fn list_installed(&self) -> Result<Vec<InstalledExtension>, BackendError> {
        self.with(|s| {
            Ok(s.installed
                .iter()
                .map(|(id, v)| InstalledExtension {
                    id: id.clone(),
                    version: v.clone(),
                })
                .collect())
        })
    }

    fn install(&self, request: &InstallRequest) -> Result<(), BackendError> {
        self.with(|s| {
            s.calls.push(FakeCall::Install(request.clone()));
            if s.failing.contains(&request.id) {
                return Err(failure(&request.id));
            }
            let version = request.version.clone().unwrap_or_else(|| "9.9.9".into());
            s.installed.insert(request.id.clone(), version);
            Ok(())
        })
    }

    fn uninstall(&self, id: &ExtensionId) -> Result<(), BackendError> {
        self.with(|s| {
            s.calls.push(FakeCall::Uninstall(id.clone()));
            if s.failing.contains(id) {
                return Err(failure(id));
            }
            s.installed.shift_remove(id);
            Ok(())
        })
    }

    fn update_all(&self) -> Result<(), BackendError> {
        self.with(|s| {
            s.calls.push(FakeCall::UpdateAll);
            Ok(())
        })
    }
}
