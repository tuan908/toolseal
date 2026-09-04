mod product;

pub use product::{
    CatalogDiff, ChangedTool, LOCKFILE_VERSION, ToolSealError, ToolSealLock, Verification,
    create_lock, diff_catalogs, parse_catalog, parse_lock, verify_lock,
};

use std::fmt;

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const CATALOG_FORMAT: &str = "toolseal/catalog/v1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CatalogFingerprint {
    pub format: &'static str,
    pub algorithm: &'static str,
    pub digest: String,
    pub tool_count: usize,
}

impl CatalogFingerprint {
    pub fn prefixed_digest(&self) -> String {
        format!("{}:{}", self.algorithm, self.digest)
    }
}

#[derive(Debug)]
pub enum FingerprintError {
    Serialization(serde_json::Error),
    MissingToolName { index: usize },
    DuplicateToolName { name: String },
}

impl fmt::Display for FingerprintError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Serialization(error) => {
                write!(formatter, "unable to serialize tool catalog: {error}")
            }
            Self::MissingToolName { index } => {
                write!(formatter, "tool at index {index} is missing a string name")
            }
            Self::DuplicateToolName { name } => write!(formatter, "duplicate tool name: {name}"),
        }
    }
}

impl std::error::Error for FingerprintError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Serialization(error) => Some(error),
            Self::MissingToolName { .. } | Self::DuplicateToolName { .. } => None,
        }
    }
}

impl From<serde_json::Error> for FingerprintError {
    fn from(error: serde_json::Error) -> Self {
        Self::Serialization(error)
    }
}

pub fn fingerprint_tools<T: Serialize>(
    tools: &[T],
) -> Result<CatalogFingerprint, FingerprintError> {
    let normalized = normalize_tools(tools)?;
    let envelope = serde_json::json!({
        "format": CATALOG_FORMAT,
        "tools": normalized,
    });
    let canonical = canonical_json(envelope);
    let bytes = serde_json::to_vec(&canonical)?;
    let digest = format!("{:x}", Sha256::digest(bytes));

    Ok(CatalogFingerprint {
        format: CATALOG_FORMAT,
        algorithm: "sha256",
        digest,
        tool_count: tools.len(),
    })
}

fn normalize_tools<T: Serialize>(tools: &[T]) -> Result<Vec<Value>, FingerprintError> {
    let mut normalized = Vec::with_capacity(tools.len());

    for (index, tool) in tools.iter().enumerate() {
        let value = canonical_json(serde_json::to_value(tool)?);
        let Some(name) = value.get("name").and_then(Value::as_str) else {
            return Err(FingerprintError::MissingToolName { index });
        };
        normalized.push((name.to_owned(), value));
    }

    normalized.sort_by(|left, right| left.0.cmp(&right.0));
    for duplicate in normalized.windows(2) {
        if duplicate[0].0 == duplicate[1].0 {
            return Err(FingerprintError::DuplicateToolName {
                name: duplicate[0].0.clone(),
            });
        }
    }

    Ok(normalized.into_iter().map(|(_, value)| value).collect())
}

fn canonical_json(value: Value) -> Value {
    match value {
        Value::Array(values) => Value::Array(values.into_iter().map(canonical_json).collect()),
        Value::Object(values) => {
            let mut entries = values.into_iter().collect::<Vec<_>>();
            entries.sort_by(|left, right| left.0.cmp(&right.0));
            let mut sorted = serde_json::Map::new();
            for (key, value) in entries {
                sorted.insert(key, canonical_json(value));
            }
            Value::Object(sorted)
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn read_tool() -> Value {
        json!({
            "name": "read_file",
            "description": "Read a file",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" }
                },
                "required": ["path"]
            }
        })
    }

    #[test]
    fn fingerprint_is_independent_of_tool_order() {
        let read = read_tool();
        let search = json!({
            "name": "search",
            "description": "Search files",
            "inputSchema": { "type": "object" }
        });

        let forward = fingerprint_tools(&[read.clone(), search.clone()]).unwrap();
        let reversed = fingerprint_tools(&[search, read]).unwrap();

        assert_eq!(forward, reversed);
    }

    #[test]
    fn fingerprint_changes_when_declared_capabilities_change() {
        let original = fingerprint_tools(&[read_tool()]).unwrap();
        let changed = fingerprint_tools(&[json!({
            "name": "read_file",
            "description": "Read any file",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string" }
                },
                "required": ["path"]
            }
        })])
        .unwrap();

        assert_ne!(original.digest, changed.digest);
    }

    #[test]
    fn fixed_v1_test_vector_is_stable() {
        let fingerprint = fingerprint_tools(&[read_tool()]).unwrap();

        assert_eq!(
            fingerprint.prefixed_digest(),
            "sha256:a7f8050ac787d46fef79505e907fc6aa06fbaf3394de75afa409144c06ac8b8f"
        );
    }

    #[test]
    fn duplicate_tool_names_are_rejected() {
        let error = fingerprint_tools(&[read_tool(), read_tool()]).unwrap_err();

        assert!(matches!(
            error,
            FingerprintError::DuplicateToolName { name } if name == "read_file"
        ));
    }
}
