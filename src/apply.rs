//! Executes a [`Plan`] sequentially through an [`ExtensionManager`].

use crate::backend::{BackendError, ExtensionManager, InstallRequest};
use crate::plan::{Action, Plan};

#[derive(Debug)]
pub enum Event<'a> {
    Started {
        index: usize,
        total: usize,
        action: &'a Action,
    },
    Finished {
        index: usize,
        total: usize,
        action: &'a Action,
        result: &'a Result<(), BackendError>,
    },
}

#[derive(Debug, Default)]
pub struct Report {
    pub succeeded: usize,
    pub failed: Vec<(Action, String)>,
}

impl Report {
    pub fn is_success(&self) -> bool {
        self.failed.is_empty()
    }
}

pub fn execute(backend: &dyn ExtensionManager, action: &Action) -> Result<(), BackendError> {
    match action {
        Action::Uninstall { id, .. } => backend.uninstall(id),
        Action::Install { request, .. } => backend.install(request),
        Action::Update { id } => backend.install(&InstallRequest {
            force: true,
            ..InstallRequest::latest(id.clone())
        }),
        Action::UpdateAll => backend.update_all(),
    }
}

/// Runs all actions; a failure does not stop the remaining actions.
pub fn apply(
    plan: &Plan,
    backend: &dyn ExtensionManager,
    mut on_event: impl FnMut(Event<'_>),
) -> Report {
    let total = plan.actions.len();
    let mut report = Report::default();
    for (index, action) in plan.actions.iter().enumerate() {
        on_event(Event::Started {
            index,
            total,
            action,
        });
        let result = execute(backend, action);
        on_event(Event::Finished {
            index,
            total,
            action,
            result: &result,
        });
        match result {
            Ok(()) => report.succeeded += 1,
            Err(e) => report.failed.push((action.clone(), e.to_string())),
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{FakeBackend, FakeCall};
    use crate::id::ExtensionId;

    fn id(s: &str) -> ExtensionId {
        ExtensionId::parse(s).unwrap()
    }

    #[test]
    fn continues_after_failure() {
        let fake = FakeBackend::with_installed([("a.old", "1")]);
        fake.fail_on("a.bad");
        let plan = Plan {
            actions: vec![
                Action::Uninstall {
                    id: id("a.old"),
                    reason: "x".into(),
                },
                Action::Install {
                    request: InstallRequest::latest(id("a.bad")),
                    reason: "x".into(),
                },
                Action::Update { id: id("a.good") },
            ],
            ..Plan::default()
        };
        let mut started = 0;
        let report = apply(&plan, &fake, |e| {
            if matches!(e, Event::Started { .. }) {
                started += 1;
            }
        });
        assert_eq!(started, 3);
        assert_eq!(report.succeeded, 2);
        assert_eq!(report.failed.len(), 1);
        let calls = fake.calls();
        assert_eq!(calls[0], FakeCall::Uninstall(id("a.old")));
        assert!(matches!(&calls[2], FakeCall::Install(r) if r.force));
    }
}
