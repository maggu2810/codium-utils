//! Extension identifiers (`publisher.name`).

use std::fmt;
use std::str::FromStr;

use thiserror::Error;

/// A VSCodium extension id of the form `publisher.name`.
///
/// Ids are compared case-insensitively by VSCodium, so they are normalised
/// to lower case on construction.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ExtensionId(String);

#[derive(Debug, Error, PartialEq, Eq)]
#[error("invalid extension id `{0}`: expected `publisher.name`")]
pub struct InvalidExtensionId(pub String);

impl ExtensionId {
    /// Parses an id, normalising it to lower case.
    pub fn parse(s: &str) -> Result<Self, InvalidExtensionId> {
        let s = s.trim();
        let valid = match s.split_once('.') {
            Some((publisher, name)) => {
                !publisher.is_empty()
                    && !name.is_empty()
                    && s.chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
            }
            None => false,
        };
        if valid {
            Ok(Self(s.to_ascii_lowercase()))
        } else {
            Err(InvalidExtensionId(s.to_owned()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn publisher(&self) -> &str {
        self.0.split_once('.').map_or(&self.0, |(p, _)| p)
    }

    pub fn name(&self) -> &str {
        self.0.split_once('.').map_or("", |(_, n)| n)
    }

    /// Web page of the extension on Open VSX.
    pub fn open_vsx_url(&self, gallery_url: &str) -> String {
        format!(
            "{}/extension/{}/{}",
            gallery_url.trim_end_matches('/'),
            self.publisher(),
            self.name()
        )
    }
}

impl fmt::Display for ExtensionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for ExtensionId {
    type Err = InvalidExtensionId;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl serde::Serialize for ExtensionId {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_lowercases() {
        let id = ExtensionId::parse("LLVM-VS-Code-Extensions.vscode-clangd").unwrap();
        assert_eq!(id.as_str(), "llvm-vs-code-extensions.vscode-clangd");
        assert_eq!(id.publisher(), "llvm-vs-code-extensions");
        assert_eq!(id.name(), "vscode-clangd");
    }

    #[test]
    fn rejects_invalid() {
        for s in ["", "nodot", ".name", "publisher.", "a b.c", "a.b@1.0"] {
            assert!(ExtensionId::parse(s).is_err(), "{s}");
        }
    }

    #[test]
    fn open_vsx_url() {
        let id = ExtensionId::parse("jebbs.plantuml").unwrap();
        assert_eq!(
            id.open_vsx_url("https://open-vsx.org/"),
            "https://open-vsx.org/extension/jebbs/plantuml"
        );
    }
}
