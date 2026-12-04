//! Detection of the current OS / distribution to select `system_packages`.

use indexmap::IndexMap;

use crate::catalog::{Packages, SystemPackages};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Platform {
    /// `linux`, `macos`, `windows`, or another `std::env::consts::OS` value.
    pub os: String,
    /// Linux only: `ID` followed by the entries of `ID_LIKE` from os-release.
    pub distro_ids: Vec<String>,
}

impl Platform {
    pub fn detect() -> Self {
        let os = std::env::consts::OS.to_owned();
        let distro_ids = if os == "linux" {
            ["/etc/os-release", "/usr/lib/os-release"]
                .iter()
                .find_map(|p| std::fs::read_to_string(p).ok())
                .map(|text| parse_os_release(&text))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        Self { os, distro_ids }
    }

    /// Packages for this platform as `(label, packages)` pairs.
    ///
    /// On Linux the first distribution id (`ID`, then `ID_LIKE`) with an
    /// entry wins. On other systems all package managers are returned.
    pub fn select<'a>(&self, pkgs: &'a SystemPackages) -> Vec<(&'a str, &'a Packages)> {
        let Some(by_source) = pkgs.0.get(&self.os) else {
            return Vec::new();
        };
        if self.os == "linux" {
            self.distro_ids
                .iter()
                .find_map(|id| by_source.get_key_value(id))
                .map(|(k, v)| vec![(k.as_str(), v)])
                .unwrap_or_default()
        } else {
            by_source.iter().map(|(k, v)| (k.as_str(), v)).collect()
        }
    }

    /// Short human-readable description, e.g. `linux (fedora)`.
    pub fn describe(&self) -> String {
        match self.distro_ids.first() {
            Some(id) => format!("{} ({id})", self.os),
            None => self.os.clone(),
        }
    }
}

/// Packages of one or more extensions, merged and without duplicates;
/// turns them into install commands.
#[derive(Debug, Default)]
pub struct InstallSet {
    /// Distribution id or package manager → native packages.
    native: IndexMap<String, Vec<String>>,
    /// User-level installer → packages.
    user: IndexMap<String, Vec<String>>,
}

impl InstallSet {
    /// Install set of everything selected for this platform.
    pub fn for_platform(platform: &Platform, pkgs: &SystemPackages) -> Self {
        let mut set = Self::default();
        set.add_all(platform, pkgs);
        set
    }

    pub fn add_all(&mut self, platform: &Platform, pkgs: &SystemPackages) {
        for (source, p) in platform.select(pkgs) {
            self.add(source, p);
        }
    }

    pub fn add(&mut self, source: &str, packages: &Packages) {
        if !packages.native.is_empty() {
            merge(
                self.native.entry(source.to_owned()).or_default(),
                &packages.native,
            );
        }
        for (installer, pkgs) in &packages.user {
            merge(self.user.entry(installer.clone()).or_default(), pkgs);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.native.is_empty() && self.user.is_empty()
    }

    /// Commands in execution order: native packages first (they may
    /// provide a user-level installer such as `go`), then user-level ones.
    /// `Err` holds a description for a source without a known command.
    pub fn commands(&self) -> Vec<Result<String, String>> {
        let native = self.native.iter().map(|(source, pkgs)| {
            native_command(source, pkgs).ok_or_else(|| format!("{source}: {}", pkgs.join(" ")))
        });
        let user = self
            .user
            .iter()
            .flat_map(|(installer, pkgs)| user_commands(installer, pkgs))
            .map(Ok);
        native.chain(user).collect()
    }
}

fn merge(list: &mut Vec<String>, packages: &[String]) {
    for p in packages {
        if !list.contains(p) {
            list.push(p.clone());
        }
    }
}

/// Commands of a user-level installer (no `sudo`).
fn user_commands(installer: &str, packages: &[String]) -> Vec<String> {
    match installer {
        // Several packages in one `go install` must share a module.
        "go" => packages.iter().map(|p| format!("go install {p}")).collect(),
        _ => vec![format!("{installer} install {}", packages.join(" "))],
    }
}

/// Install command for native packages of a distribution id or package
/// manager, if the tool is known.
fn native_command(source: &str, packages: &[String]) -> Option<String> {
    let prefix = match source {
        "fedora" | "rhel" | "centos" | "rocky" | "almalinux" => "sudo dnf install",
        "debian" | "ubuntu" | "linuxmint" | "pop" => "sudo apt install",
        "arch" | "manjaro" | "endeavouros" => "sudo pacman -S --needed",
        s if s.starts_with("opensuse") || s == "suse" => "sudo zypper install",
        "brew" => "brew install",
        "port" => "sudo port install",
        "winget" => "winget install",
        "choco" => "choco install",
        "scoop" => "scoop install",
        _ => return None,
    };
    if packages.is_empty() {
        return None;
    }
    Some(format!("{prefix} {}", packages.join(" ")))
}

fn parse_os_release(text: &str) -> Vec<String> {
    let mut id = None;
    let mut like = Vec::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches(|c| c == '"' || c == '\'');
        match key.trim() {
            "ID" => id = Some(value.to_ascii_lowercase()),
            "ID_LIKE" => {
                like = value
                    .split_whitespace()
                    .map(str::to_ascii_lowercase)
                    .collect();
            }
            _ => {}
        }
    }
    id.into_iter().chain(like).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use indexmap::IndexMap;

    fn pkgs() -> SystemPackages {
        let mut linux = IndexMap::new();
        let mut fedora = Packages::native(&["clang-tools-extra", "golang"]);
        fedora
            .user
            .insert("go".into(), vec!["a/b@latest".into(), "c/d@latest".into()]);
        linux.insert("fedora".to_owned(), fedora);
        linux.insert("debian".to_owned(), Packages::native(&["clangd"]));
        let mut macos = IndexMap::new();
        macos.insert("brew".to_owned(), Packages::native(&["llvm"]));
        macos.insert("port".to_owned(), Packages::native(&["clang-19"]));
        let mut all = IndexMap::new();
        all.insert("linux".to_owned(), linux);
        all.insert("macos".to_owned(), macos);
        SystemPackages(all)
    }

    #[test]
    fn os_release() {
        let ids = parse_os_release("NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\n");
        assert_eq!(ids, vec!["ubuntu", "debian"]);
        let ids = parse_os_release("ID=\"rocky\"\nID_LIKE=\"rhel centos fedora\"\n");
        assert_eq!(ids, vec!["rocky", "rhel", "centos", "fedora"]);
    }

    #[test]
    fn linux_falls_back_to_id_like() {
        let p = Platform {
            os: "linux".into(),
            distro_ids: vec!["ubuntu".into(), "debian".into()],
        };
        let pkgs = pkgs();
        let sel = p.select(&pkgs);
        assert_eq!(sel.len(), 1);
        assert_eq!(sel[0].0, "debian");
        let p = Platform {
            os: "linux".into(),
            distro_ids: vec!["gentoo".into()],
        };
        assert!(p.select(&pkgs).is_empty());
    }

    #[test]
    fn native_commands_first_then_user_installers() {
        let p = Platform {
            os: "linux".into(),
            distro_ids: vec!["fedora".into()],
        };
        let mut set = InstallSet::for_platform(&p, &pkgs());
        set.add_all(&p, &pkgs());
        assert_eq!(
            set.commands(),
            [
                Ok("sudo dnf install clang-tools-extra golang".to_owned()),
                Ok("go install a/b@latest".to_owned()),
                Ok("go install c/d@latest".to_owned()),
            ]
        );
    }

    #[test]
    fn unknown_source_has_no_command() {
        let mut set = InstallSet::default();
        set.add("gentoo", &Packages::native(&["x"]));
        assert_eq!(set.commands(), [Err("gentoo: x".to_owned())]);
    }

    #[test]
    fn macos_lists_all_managers() {
        let p = Platform {
            os: "macos".into(),
            distro_ids: vec![],
        };
        let pkgs = pkgs();
        let labels: Vec<_> = p.select(&pkgs).into_iter().map(|(l, _)| l).collect();
        assert_eq!(labels, vec!["brew", "port"]);
    }
}
