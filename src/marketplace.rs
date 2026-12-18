//! Optional Open VSX client (ADR 0005): latest versions, descriptions,
//! search. Uses the platform trust store (corporate CAs) and honours
//! `HTTPS_PROXY` / `NO_PROXY`. Responses are cached on disk.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use ureq::tls::{RootCerts, TlsConfig};

use crate::id::ExtensionId;

/// How long cached entries are considered fresh.
pub const CACHE_TTL: Duration = Duration::from_secs(6 * 60 * 60);
const PARALLEL_REQUESTS: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionInfo {
    pub id: String,
    /// Latest *stable* version that runs on the installed VSCodium (what
    /// `codium --install-extension` installs).
    pub version: String,
    /// Latest pre-release version, if newer than the stable one.
    #[serde(default)]
    pub pre_release_version: Option<String>,
    /// Newer stable version that needs a newer VSCodium.
    #[serde(default)]
    pub incompatible: Option<IncompatibleVersion>,
    pub display_name: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub deprecated: bool,
}

/// A version whose `engines.vscode` excludes the installed VSCodium.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncompatibleVersion {
    pub version: String,
    /// Required VS Code version range, e.g. `^1.144.0`.
    pub engine: String,
}

impl std::fmt::Display for IncompatibleVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (needs VSCodium {})", self.version, self.engine)
    }
}

impl ExtensionInfo {
    /// Latest version of the channel in use (`pre_release`: catalog flag).
    pub fn latest(&self, pre_release: bool) -> &str {
        match (&self.pre_release_version, pre_release) {
            (Some(v), true) => v,
            _ => &self.version,
        }
    }

    pub fn extension_id(&self) -> Option<ExtensionId> {
        ExtensionId::parse(&self.id).ok()
    }
}

#[derive(Debug, Error)]
pub enum MarketError {
    #[error("request to {url} failed: {source}")]
    Http {
        url: String,
        #[source]
        source: Box<ureq::Error>,
    },
    #[error("{url} returned HTTP {status}")]
    Status { url: String, status: u16 },
}

/// Response shape of `/api/{namespace}/{name}` and search entries.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApiExtension {
    namespace: String,
    name: String,
    version: String,
    display_name: Option<String>,
    description: Option<String>,
    #[serde(default)]
    deprecated: bool,
    #[serde(default)]
    pre_release: bool,
    #[serde(default)]
    engines: BTreeMap<String, String>,
}

impl From<ApiExtension> for ExtensionInfo {
    fn from(a: ApiExtension) -> Self {
        Self {
            id: format!("{}.{}", a.namespace, a.name).to_ascii_lowercase(),
            version: a.version,
            pre_release_version: None,
            incompatible: None,
            display_name: a.display_name.filter(|s| !s.is_empty()),
            description: a.description.filter(|s| !s.is_empty()),
            deprecated: a.deprecated,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct GalleryResponse {
    #[serde(default)]
    results: Vec<GalleryResult>,
}

#[derive(Debug, Default, Deserialize)]
struct GalleryResult {
    #[serde(default)]
    extensions: Vec<GalleryExtension>,
}

#[derive(Debug, Default, Deserialize)]
struct GalleryExtension {
    #[serde(default)]
    versions: Vec<GalleryVersion>,
}

#[derive(Debug, Default, Deserialize)]
struct GalleryVersion {
    version: String,
    #[serde(default)]
    properties: Vec<GalleryProperty>,
}

#[derive(Debug, Default, Deserialize)]
struct GalleryProperty {
    key: String,
    value: String,
}

impl GalleryVersion {
    fn property(&self, name: &str) -> Option<&str> {
        self.properties
            .iter()
            .find(|p| p.key.strip_prefix("Microsoft.VisualStudio.Code.") == Some(name))
            .map(|p| p.value.as_str())
    }

    fn is_pre_release(&self) -> bool {
        self.property("PreRelease") == Some("true")
    }

    fn runs_on(&self, codium: Option<&str>) -> bool {
        engine_accepts(self.property("Engine"), codium)
    }
}

impl GalleryResponse {
    /// Sets the version fields of `info` to what VSCodium `codium` would
    /// install. Keeps `info` unchanged if no version is suitable.
    fn select_versions(&self, codium: Option<&str>, info: &mut ExtensionInfo) {
        // Versions are listed newest first.
        let versions = || {
            self.results
                .first()
                .and_then(|r| r.extensions.first())
                .into_iter()
                .flat_map(|e| &e.versions)
        };
        let Some(newest) = versions().find(|v| v.runs_on(codium)) else {
            return;
        };
        let stable = versions().find(|v| !v.is_pre_release() && v.runs_on(codium));
        info.version = stable.unwrap_or(newest).version.clone();
        info.pre_release_version =
            (stable.is_some() && newest.is_pre_release()).then(|| newest.version.clone());
        info.incompatible = versions()
            .find(|v| !v.is_pre_release())
            .filter(|v| !v.runs_on(codium))
            .map(|v| IncompatibleVersion {
                version: v.version.clone(),
                engine: v.property("Engine").unwrap_or_default().to_owned(),
            });
    }
}

#[derive(Debug, Deserialize)]
struct ApiSearch {
    #[serde(default)]
    extensions: Vec<ApiExtension>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Cache {
    /// VSCodium version the entries were selected for.
    #[serde(default)]
    codium_version: Option<String>,
    /// id → (unix seconds fetched, info; `None` = not found).
    entries: BTreeMap<String, (u64, Option<ExtensionInfo>)>,
}

pub struct OpenVsx {
    agent: ureq::Agent,
    base_url: String,
    cache_path: Option<PathBuf>,
    cache: Mutex<Cache>,
    codium_version: Option<String>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Default cache file: `$XDG_CACHE_HOME/codium-setup/open-vsx-v3.json`.
pub fn default_cache_path() -> Option<PathBuf> {
    use etcetera::BaseStrategy;
    etcetera::choose_base_strategy().ok().map(|s| {
        s.cache_dir()
            .join(crate::config::APP_DIR)
            .join("open-vsx-v3.json")
    })
}

impl OpenVsx {
    /// `codium_version`: installed VSCodium, used to skip extension versions
    /// that need a newer one; `None` disables this check.
    pub fn new(
        base_url: &str,
        cache_path: Option<PathBuf>,
        codium_version: Option<String>,
    ) -> Self {
        let config = ureq::Agent::config_builder()
            .tls_config(
                TlsConfig::builder()
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .timeout_global(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .user_agent(concat!("codium-setup/", env!("CARGO_PKG_VERSION")))
            .build();
        let cache = cache_path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str::<Cache>(&t).ok())
            // A different VSCodium may accept different extension versions.
            .filter(|c| c.codium_version == codium_version)
            .unwrap_or_else(|| Cache {
                codium_version: codium_version.clone(),
                ..Cache::default()
            });
        Self {
            agent: config.into(),
            base_url: base_url.trim_end_matches('/').to_owned(),
            cache_path,
            cache: Mutex::new(cache),
            codium_version,
        }
    }

    fn get<T: serde::de::DeserializeOwned>(&self, url: &str) -> Result<Option<T>, MarketError> {
        let http = |source| MarketError::Http {
            url: url.to_owned(),
            source: Box::new(source),
        };
        let mut resp = self.agent.get(url).call().map_err(http)?;
        match resp.status().as_u16() {
            200 => resp.body_mut().read_json().map(Some).map_err(http),
            404 => Ok(None),
            status => Err(MarketError::Status {
                url: url.to_owned(),
                status,
            }),
        }
    }

    /// Latest published version and metadata; `Ok(None)` if unknown on Open VSX.
    pub fn info(&self, id: &ExtensionId) -> Result<Option<ExtensionInfo>, MarketError> {
        if let Ok(cache) = self.cache.lock()
            && let Some((at, info)) = cache.entries.get(id.as_str())
            && now().saturating_sub(*at) < CACHE_TTL.as_secs()
        {
            return Ok(info.clone());
        }
        let url = format!("{}/api/{}/{}", self.base_url, id.publisher(), id.name());
        let Some(api) = self.get::<ApiExtension>(&url)? else {
            return self.remember(id, None);
        };
        let codium = self.codium_version.as_deref();
        let engine = api.engines.get("vscode").map(String::as_str);
        // The REST API reports the newest version, including pre-releases
        // (e.g. GitLens nightlies) and versions for a newer VSCodium. VSCodium
        // installs the newest stable one it can run.
        let ambiguous = api.pre_release || !engine_accepts(engine, codium);
        let mut info = ExtensionInfo::from(api);
        if ambiguous {
            self.gallery(id)?.select_versions(codium, &mut info);
        }
        self.remember(id, Some(info))
    }

    fn remember(
        &self,
        id: &ExtensionId,
        info: Option<ExtensionInfo>,
    ) -> Result<Option<ExtensionInfo>, MarketError> {
        if let Ok(mut cache) = self.cache.lock() {
            cache.entries.insert(id.to_string(), (now(), info.clone()));
        }
        Ok(info)
    }

    /// All versions with their properties, via the VS Code compatible gallery
    /// endpoint (the one VSCodium uses itself).
    fn gallery(&self, id: &ExtensionId) -> Result<GalleryResponse, MarketError> {
        let url = format!("{}/vscode/gallery/extensionquery", self.base_url);
        let http = |source| MarketError::Http {
            url: url.clone(),
            source: Box::new(source),
        };
        let body = serde_json::json!({
            "filters": [{
                "criteria": [{ "filterType": 7, "value": id.as_str() }],
                "pageNumber": 1,
                "pageSize": 1
            }],
            // IncludeVersions | IncludeVersionProperties
            "flags": 0x1 | 0x10
        });
        let mut resp = self
            .agent
            .post(&url)
            .header("Accept", "application/json;api-version=3.0-preview.1")
            .send_json(&body)
            .map_err(http)?;
        let status = resp.status().as_u16();
        if status != 200 {
            return Err(MarketError::Status { url, status });
        }
        resp.body_mut().read_json().map_err(http)
    }

    /// Fetches several extensions in parallel. Errors are kept per id.
    pub fn info_many(
        &self,
        ids: &[ExtensionId],
    ) -> IndexMap<ExtensionId, Result<Option<ExtensionInfo>, String>> {
        let mut out = IndexMap::new();
        for chunk in ids.chunks(PARALLEL_REQUESTS) {
            let results: Vec<_> = std::thread::scope(|s| {
                let handles: Vec<_> = chunk
                    .iter()
                    .map(|id| {
                        s.spawn(move || (id.clone(), self.info(id).map_err(|e| e.to_string())))
                    })
                    .collect();
                handles.into_iter().filter_map(|h| h.join().ok()).collect()
            });
            out.extend(results);
        }
        self.save_cache();
        out
    }

    pub fn search(&self, query: &str, size: usize) -> Result<Vec<ExtensionInfo>, MarketError> {
        let url = format!(
            "{}/api/-/search?query={}&size={size}&sortBy=relevance",
            self.base_url,
            encode(query)
        );
        Ok(self
            .get::<ApiSearch>(&url)?
            .map(|r| r.extensions.into_iter().map(ExtensionInfo::from).collect())
            .unwrap_or_default())
    }

    /// Writes the cache file (best effort).
    pub fn save_cache(&self) {
        let (Some(path), Ok(cache)) = (&self.cache_path, self.cache.lock()) else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string(&*cache) {
            let _ = std::fs::write(path, text);
        }
    }
}

/// Percent-encodes a query parameter value.
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Compares dotted versions numerically (`1.10.0` > `1.9.3`); non-numeric
/// parts are compared as text.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let parts = |s: &str| -> Vec<String> { s.split(['.', '-', '+']).map(str::to_owned).collect() };
    let (pa, pb) = (parts(a), parts(b));
    for i in 0..pa.len().max(pb.len()) {
        let (x, y) = (pa.get(i), pb.get(i));
        let ord = match (x, y) {
            (Some(x), Some(y)) => match (x.parse::<u64>(), y.parse::<u64>()) {
                (Ok(x), Ok(y)) => x.cmp(&y),
                _ => x.cmp(y),
            },
            (Some(_), None) => Ordering::Greater,
            (None, Some(_)) => Ordering::Less,
            (None, None) => Ordering::Equal,
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }
    Ordering::Equal
}

/// Whether VSCodium version `codium` satisfies `engine` (`engines.vscode`),
/// following VS Code's own rules: `*`, `^1.2.3`, `>=1.2.3`, `1.2.x`, `1.2.3`.
/// Unknown or unparsable values count as compatible.
fn engine_accepts(engine: Option<&str>, codium: Option<&str>) -> bool {
    let (Some(engine), Some(codium)) = (engine.map(str::trim), codium) else {
        return true;
    };
    // `None` in a component is the wildcard `x`.
    let parse = |s: &str| -> Option<[Option<u64>; 3]> {
        let mut parts = s.split('-').next()?.split('.').map(|p| match p {
            "x" | "*" => Some(None),
            _ => p.parse().ok().map(Some),
        });
        Some([parts.next()??, parts.next()??, parts.next()??])
    };
    let (caret, minimum, base) = if let Some(v) = engine.strip_prefix('^') {
        (true, false, v)
    } else if let Some(v) = engine.strip_prefix(">=") {
        (false, true, v)
    } else {
        (false, false, engine)
    };
    let (Some(want), Some(have)) = (parse(base.trim()), parse(codium.trim())) else {
        return true;
    };
    let at_least = have.map(Option::unwrap_or_default) >= want.map(Option::unwrap_or_default);
    if minimum {
        at_least
    } else if caret {
        at_least && (want[0].is_none() || want[0] == have[0])
    } else {
        want.iter().zip(&have).all(|(w, h)| w.is_none() || w == h)
    }
}

/// `true` if `latest` is newer than `installed`.
pub fn is_newer(latest: &str, installed: &str) -> bool {
    compare_versions(latest, installed) == Ordering::Greater
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(version: &str) -> ExtensionInfo {
        ExtensionInfo {
            id: "a.b".into(),
            version: version.into(),
            pre_release_version: None,
            incompatible: None,
            display_name: None,
            description: None,
            deprecated: false,
        }
    }

    #[test]
    fn versions() {
        assert!(is_newer("1.10.0", "1.9.3"));
        assert!(is_newer("0.6.1", "0.6.0"));
        assert!(!is_newer("0.6.0", "0.6.0"));
        assert!(!is_newer("1.2.0", "1.10.0"));
        assert!(is_newer("1.2.1", "1.2"));
    }

    #[test]
    fn encodes_query() {
        assert_eq!(encode("c++ tools"), "c%2B%2B%20tools");
    }

    #[test]
    fn parses_api_response() {
        let json = r#"{"namespace":"LLVM-VS-Code-Extensions","name":"vscode-clangd","version":"0.6.0",
            "displayName":"clangd","description":"C/C++ completion","deprecated":false,"files":{}}"#;
        let api: ApiExtension = serde_json::from_str(json).unwrap();
        let info = ExtensionInfo::from(api);
        assert_eq!(info.id, "llvm-vs-code-extensions.vscode-clangd");
        assert_eq!(info.extension_id().unwrap().name(), "vscode-clangd");
    }

    #[test]
    fn gallery_latest_stable_skips_pre_releases() {
        let json = r#"{"results":[{"extensions":[{"versions":[
            {"version":"2026.12.3","properties":[{"key":"Microsoft.VisualStudio.Code.PreRelease","value":"true"}]},
            {"version":"2026.12.2","properties":[{"key":"Microsoft.VisualStudio.Code.PreRelease","value":"true"}]},
            {"version":"19.7.0","properties":[{"key":"Microsoft.VisualStudio.Code.Engine","value":"^1.90.0"}]},
            {"version":"19.6.0"}]}]}]}"#;
        let g: GalleryResponse = serde_json::from_str(json).unwrap();
        let mut info = sample("2026.12.3");
        g.select_versions(Some("1.143.17232"), &mut info);
        assert_eq!(info.latest(false), "19.7.0");
        assert_eq!(info.latest(true), "2026.12.3");
        assert_eq!(info.incompatible, None);
    }

    /// rust-analyzer, December 2026: both channels moved to a VS Code version
    /// that VSCodium had not reached yet.
    #[test]
    fn gallery_skips_versions_for_newer_codium() {
        let json = r#"{"results":[{"extensions":[{"versions":[
            {"version":"0.4.3158","properties":[
                {"key":"Microsoft.VisualStudio.Code.Engine","value":"^1.144.0"},
                {"key":"Microsoft.VisualStudio.Code.PreRelease","value":"true"}]},
            {"version":"0.3.3154","properties":[{"key":"Microsoft.VisualStudio.Code.Engine","value":"^1.144.0"}]},
            {"version":"0.3.3113","properties":[{"key":"Microsoft.VisualStudio.Code.Engine","value":"^1.93.0"}]}
            ]}]}]}"#;
        let g: GalleryResponse = serde_json::from_str(json).unwrap();

        let mut old = sample("0.4.3158");
        g.select_versions(Some("1.143.17232"), &mut old);
        assert_eq!(old.version, "0.3.3113");
        assert_eq!(old.pre_release_version, None);
        assert_eq!(
            old.incompatible.unwrap().to_string(),
            "0.3.3154 (needs VSCodium ^1.144.0)"
        );

        for codium in [Some("1.144.100"), None] {
            let mut new = sample("0.4.3158");
            g.select_versions(codium, &mut new);
            assert_eq!(new.version, "0.3.3154");
            assert_eq!(new.pre_release_version.as_deref(), Some("0.4.3158"));
            assert_eq!(new.incompatible, None);
        }
    }

    #[test]
    fn engine_ranges() {
        let ok = |engine, codium| engine_accepts(Some(engine), Some(codium));
        assert!(ok("^1.93.0", "1.143.17232"));
        assert!(ok("^1.143.0", "1.143.17232"));
        assert!(!ok("^1.144.0", "1.143.17232"));
        assert!(!ok("^1.93.0", "2.0.0"));
        assert!(ok(">=1.93.0", "2.0.0"));
        assert!(!ok(">=1.144.0", "1.143.17232"));
        assert!(ok("*", "1.143.17232"));
        assert!(ok("1.143.x", "1.143.17232"));
        assert!(!ok("1.142.x", "1.143.17232"));
        assert!(!ok("^1.144.0-insider", "1.143.17232"));
        assert!(ok("garbage", "1.143.17232"));
        assert!(engine_accepts(None, Some("1.143.0")));
        assert!(engine_accepts(Some("^1.144.0"), None));
    }

    #[test]
    fn cache_is_dropped_for_another_codium_version() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.json");
        let id = ExtensionId::parse("a.b").unwrap();
        let open = |codium: &str| {
            OpenVsx::new(
                "http://127.0.0.1:9",
                Some(path.clone()),
                Some(codium.into()),
            )
        };
        let market = open("1.143.0");
        market.remember(&id, Some(sample("1.0.0"))).unwrap();
        market.save_cache();
        assert!(open("1.143.0").info(&id).is_ok());
        assert!(open("1.144.0").info(&id).is_err());
    }

    #[test]
    fn cache_is_used() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.json");
        let info = sample("1.0.0");
        let mut cache = Cache::default();
        cache
            .entries
            .insert("a.b".into(), (now(), Some(info.clone())));
        cache.entries.insert("a.gone".into(), (now(), None));
        std::fs::write(&path, serde_json::to_string(&cache).unwrap()).unwrap();
        // Unroutable base URL: any network access would fail.
        let market = OpenVsx::new("http://127.0.0.1:9", Some(path), None);
        assert_eq!(
            market.info(&ExtensionId::parse("a.b").unwrap()).unwrap(),
            Some(info)
        );
        assert_eq!(
            market.info(&ExtensionId::parse("a.gone").unwrap()).unwrap(),
            None
        );
        assert!(
            market
                .info(&ExtensionId::parse("a.other").unwrap())
                .is_err()
        );
    }

    /// Real network access; run with `cargo test -- --ignored`.
    #[test]
    #[ignore = "needs network"]
    fn live_open_vsx() {
        let market = OpenVsx::new("https://open-vsx.org", None, None);
        let info = market
            .info(&ExtensionId::parse("llvm-vs-code-extensions.vscode-clangd").unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(info.display_name.as_deref(), Some("clangd"));
        assert!(!market.search("clangd", 5).unwrap().is_empty());
        // GitLens publishes nightly pre-releases; stable must not be one.
        let gitlens = market
            .info(&ExtensionId::parse("eamodio.gitlens").unwrap())
            .unwrap()
            .unwrap();
        assert!(gitlens.pre_release_version.is_some(), "{gitlens:?}");
        assert!(!gitlens.version.starts_with("20"), "{gitlens:?}");
        assert!(
            market
                .info(&ExtensionId::parse("does-not.exist-xyz").unwrap())
                .unwrap()
                .is_none()
        );
    }
}
