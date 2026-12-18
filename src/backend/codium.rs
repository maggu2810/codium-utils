use std::path::PathBuf;
use std::process::{Command, Stdio};

use super::{BackendError, ExtensionManager, InstallRequest, InstalledExtension};
use crate::id::ExtensionId;

/// Drives the `codium` command line interface.
#[derive(Debug, Clone)]
pub struct CodiumCli {
    /// Program and leading arguments, e.g. `["flatpak", "run", "com.vscodium.codium"]`.
    command: Vec<String>,
    extensions_dir: Option<PathBuf>,
}

impl CodiumCli {
    pub fn new(command: Vec<String>, extensions_dir: Option<PathBuf>) -> Self {
        Self {
            command,
            extensions_dir,
        }
    }

    /// Version of VSCodium itself, e.g. `1.143.17232`.
    pub fn version(&self) -> Result<Option<String>, BackendError> {
        Ok(parse_version(&self.run(&["--version".into()])?))
    }

    fn run(&self, args: &[String]) -> Result<String, BackendError> {
        let (program, prefix) = self.command.split_first().ok_or(BackendError::NoCommand)?;
        let mut all: Vec<String> = prefix.to_vec();
        if let Some(dir) = &self.extensions_dir {
            all.push("--extensions-dir".into());
            all.push(dir.display().to_string());
        }
        all.extend_from_slice(args);

        let output = Command::new(program)
            .args(&all)
            .stdin(Stdio::null())
            .output()
            .map_err(|source| BackendError::Spawn {
                program: program.clone(),
                source,
            })?;
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        if output.status.success() {
            return Ok(stdout);
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        let combined = format!("{stdout}{stderr}");
        Err(BackendError::Failed {
            command: std::iter::once(program.as_str())
                .chain(all.iter().map(String::as_str))
                .collect::<Vec<_>>()
                .join(" "),
            status: output.status.to_string(),
            hint: hint_for(&combined),
            output: combined,
        })
    }
}

/// Recognises common failure causes and suggests a fix.
fn hint_for(output: &str) -> Option<String> {
    let lower = output.to_ascii_lowercase();
    let tls = [
        "certificate",
        "self signed",
        "self-signed",
        "unable to get local issuer",
    ];
    if tls.iter().any(|p| lower.contains(p)) && std::env::var_os("NODE_EXTRA_CA_CERTS").is_none() {
        return Some(
            "TLS certificate problem (corporate proxy?). Point NODE_EXTRA_CA_CERTS to the \
             system CA bundle, e.g. on Fedora: export \
             NODE_EXTRA_CA_CERTS=/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem"
                .into(),
        );
    }
    None
}

/// Finds the version line in the output of `--version` (version, commit,
/// architecture; possibly preceded by warnings).
fn parse_version(output: &str) -> Option<String> {
    output
        .lines()
        .map(str::trim)
        .find(|l| l.split('.').count() == 3 && l.split('.').all(|p| p.parse::<u64>().is_ok()))
        .map(str::to_owned)
}

/// Parses the output of `--list-extensions --show-versions`.
pub(crate) fn parse_list(output: &str) -> Vec<InstalledExtension> {
    output
        .lines()
        .filter_map(|line| {
            let (id, version) = line.trim().rsplit_once('@')?;
            Some(InstalledExtension {
                id: ExtensionId::parse(id).ok()?,
                version: version.to_owned(),
            })
        })
        .collect()
}

impl ExtensionManager for CodiumCli {
    fn list_installed(&self) -> Result<Vec<InstalledExtension>, BackendError> {
        let out = self.run(&["--list-extensions".into(), "--show-versions".into()])?;
        Ok(parse_list(&out))
    }

    fn install(&self, request: &InstallRequest) -> Result<(), BackendError> {
        let target = match &request.version {
            Some(v) => format!("{}@{v}", request.id),
            None => request.id.to_string(),
        };
        let mut args = vec!["--install-extension".to_owned(), target];
        if request.pre_release {
            args.push("--pre-release".into());
        }
        if request.force {
            args.push("--force".into());
        }
        self.run(&args).map(drop)
    }

    fn uninstall(&self, id: &ExtensionId) -> Result<(), BackendError> {
        self.run(&["--uninstall-extension".into(), id.to_string()])
            .map(drop)
    }

    fn update_all(&self) -> Result<(), BackendError> {
        self.run(&["--update-extensions".into()]).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_list_output() {
        let out = "Warning: something\n13xforever.language-x86-64-assembly@3.1.5\nMS-VSCode.CMake-Tools@1.24.42\n\n";
        let list = parse_list(out);
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].id.as_str(), "ms-vscode.cmake-tools");
        assert_eq!(list[1].version, "1.24.42");
    }

    #[test]
    fn parses_version_output() {
        let out = "Warning: something\n1.143.17232\nc072cf642cbb\nx64\n";
        assert_eq!(parse_version(out).as_deref(), Some("1.143.17232"));
        assert_eq!(parse_version("nonsense"), None);
    }

    #[test]
    fn missing_program_is_reported() {
        let cli = CodiumCli::new(vec!["/nonexistent/codium".into()], None);
        let err = cli.list_installed().unwrap_err();
        assert!(matches!(err, BackendError::Spawn { .. }), "{err}");
    }

    #[test]
    fn failure_contains_output() {
        let cli = CodiumCli::new(
            vec![
                "sh".into(),
                "-c".into(),
                "echo self signed certificate >&2; exit 3".into(),
                "sh".into(),
            ],
            None,
        );
        let err = cli.update_all().unwrap_err();
        let BackendError::Failed { output, .. } = &err else {
            panic!("{err}")
        };
        assert!(output.contains("self signed"));
    }
}
