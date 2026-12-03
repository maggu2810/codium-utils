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
    pub version: String,
    pub display_name: Option<String>,
    pub description: Option<String>,
    #[serde(default)]
    pub deprecated: bool,
}

impl ExtensionInfo {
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
}

impl From<ApiExtension> for ExtensionInfo {
    fn from(a: ApiExtension) -> Self {
        Self {
            id: format!("{}.{}", a.namespace, a.name).to_ascii_lowercase(),
            version: a.version,
            display_name: a.display_name.filter(|s| !s.is_empty()),
            description: a.description.filter(|s| !s.is_empty()),
            deprecated: a.deprecated,
        }
    }
}

#[derive(Debug, Deserialize)]
struct ApiSearch {
    #[serde(default)]
    extensions: Vec<ApiExtension>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Cache {
    /// id → (unix seconds fetched, info; `None` = not found).
    entries: BTreeMap<String, (u64, Option<ExtensionInfo>)>,
}

pub struct OpenVsx {
    agent: ureq::Agent,
    base_url: String,
    cache_path: Option<PathBuf>,
    cache: Mutex<Cache>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Default cache file: `$XDG_CACHE_HOME/codium-setup/open-vsx.json`.
pub fn default_cache_path() -> Option<PathBuf> {
    use etcetera::BaseStrategy;
    etcetera::choose_base_strategy().ok().map(|s| {
        s.cache_dir()
            .join(crate::config::APP_DIR)
            .join("open-vsx.json")
    })
}

impl OpenVsx {
    pub fn new(base_url: &str, cache_path: Option<PathBuf>) -> Self {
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
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        Self {
            agent: config.into(),
            base_url: base_url.trim_end_matches('/').to_owned(),
            cache_path,
            cache: Mutex::new(cache),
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
        let info = self.get::<ApiExtension>(&url)?.map(ExtensionInfo::from);
        if let Ok(mut cache) = self.cache.lock() {
            cache.entries.insert(id.to_string(), (now(), info.clone()));
        }
        Ok(info)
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

/// `true` if `latest` is newer than `installed`.
pub fn is_newer(latest: &str, installed: &str) -> bool {
    compare_versions(latest, installed) == Ordering::Greater
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn cache_is_used() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.json");
        let info = ExtensionInfo {
            id: "a.b".into(),
            version: "1.0.0".into(),
            display_name: None,
            description: None,
            deprecated: false,
        };
        let mut cache = Cache::default();
        cache
            .entries
            .insert("a.b".into(), (now(), Some(info.clone())));
        cache.entries.insert("a.gone".into(), (now(), None));
        std::fs::write(&path, serde_json::to_string(&cache).unwrap()).unwrap();
        // Unroutable base URL: any network access would fail.
        let market = OpenVsx::new("http://127.0.0.1:9", Some(path));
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
        let market = OpenVsx::new("https://open-vsx.org", None);
        let info = market
            .info(&ExtensionId::parse("llvm-vs-code-extensions.vscode-clangd").unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(info.display_name.as_deref(), Some("clangd"));
        assert!(!market.search("clangd", 5).unwrap().is_empty());
        assert!(
            market
                .info(&ExtensionId::parse("does-not.exist-xyz").unwrap())
                .unwrap()
                .is_none()
        );
    }
}
